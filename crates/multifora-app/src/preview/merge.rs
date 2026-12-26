//! Порядок страниц и отменяемая генерация миниатюр PDF и DOCX.
use crate::controller::Resources;
use multifora_core::{
    formats::{Engine, Format},
    merge::{FileStamp, PageIndex},
};
use multifora_platform::{
    craft::{
        validate_docx_package, CraftBridge, CraftOperation, CraftRunner, EngineLocator,
        InstalledRunner,
    },
    filesystem::ScratchDir,
    metadata::file_stamp,
    worker::Cancellation,
};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc,
    },
    thread,
    time::Duration,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub stamp: FileStamp,
}

impl Source {
    pub fn read(path: &Path) -> io::Result<Self> {
        Ok(Self {
            stamp: file_stamp(path)?,
            path: path.to_owned(),
        })
    }
}

pub fn sources(paths: &[PathBuf]) -> io::Result<Vec<Source>> {
    paths.iter().map(|path| Source::read(path)).collect()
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
    Layout(Vec<PageIndex>),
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

/// Готовит список страниц, а миниатюры запрашивает интерфейс по мере прокрутки.
pub fn start_visible_preview(
    resources: Resources,
    documents: impl Into<Arc<[Source]>>,
) -> io::Result<(PreviewJob, SyncSender<Vec<PageIndex>>)> {
    let documents = documents.into();
    let (sender, events) = mpsc::sync_channel(8);
    let (request, requested) = mpsc::sync_channel(1);
    let cancel = Cancellation::default();
    let token = cancel.clone();
    thread::Builder::new()
        .name("multifora-visible-pages".into())
        .spawn(move || {
            let result = render_visible(resources, &documents, &token, &sender, &requested);
            let _ = send(&sender, PreviewEvent::Finished(result), &token);
        })?;
    Ok((PreviewJob { events, cancel }, request))
}

fn render(
    resources: Resources,
    documents: &[Source],
    cancel: &Cancellation,
    sender: &SyncSender<PreviewEvent>,
) -> io::Result<()> {
    let mut bridge = preview_bridge(resources, documents, cancel)?;
    render_documents(&mut bridge, documents, cancel, sender)
}

fn preview_bridge(
    resources: Resources,
    documents: &[Source],
    cancel: &Cancellation,
) -> io::Result<CraftBridge<InstalledRunner>> {
    let mut needs_wordcraft = false;
    for source in documents
        .iter()
        .filter(|source| Format::Docx.matches_path(&source.path))
    {
        cancel.checkpoint()?;
        verify(source)?;
        validate_docx_package(&source.path)?;
        needs_wordcraft = true;
    }
    let locator = EngineLocator::new(resources.root.join("engines"), resources.engine_cache)?;
    // Предпросмотр использует уже установленные движки, чтобы избежать неожиданной загрузки.
    // Объединение документов по-прежнему может устанавливать движки по требованию.
    locator.require(Engine::PdfCraft)?;
    if needs_wordcraft {
        locator.require(Engine::WordCraft)?;
    }
    Ok(CraftBridge::new(InstalledRunner { locator }))
}

struct PreviewDocument {
    scratch: ScratchDir,
    pdf: PathBuf,
    pages: usize,
    bytes: u64,
}

impl PreviewDocument {
    fn open(
        bridge: &mut CraftBridge<impl CraftRunner>,
        source: &Source,
        cancel: &Cancellation,
    ) -> io::Result<Self> {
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
            fs::remove_file(input)?;
            path
        } else {
            input
        };
        let bytes = fs::metadata(&pdf)?.len();
        let pages = bridge.page_count(Engine::PdfCraft, &pdf, cancel)?;
        Ok(Self {
            scratch,
            pdf,
            pages,
            bytes,
        })
    }

    fn thumbnail(
        &self,
        bridge: &mut CraftBridge<impl CraftRunner>,
        index: PageIndex,
        cancel: &Cancellation,
    ) -> io::Result<Thumbnail> {
        let path = self.scratch.path().join("preview.png");
        bridge.produce(
            Engine::PdfCraft,
            CraftOperation::Render {
                input: &self.pdf,
                page: index.1,
                dpi: 36,
            },
            &path,
            cancel,
        )?;
        let mut reader = image::ImageReader::open(&path)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let image = reader
            .decode()
            .map_err(io::Error::other)?
            .thumbnail(140, 140);
        let mut png = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(io::Error::other)?;
        fs::remove_file(path)?;
        Ok(Thumbnail {
            index,
            png: png.into_inner(),
        })
    }
}

fn render_visible(
    resources: Resources,
    sources: &[Source],
    cancel: &Cancellation,
    sender: &SyncSender<PreviewEvent>,
    requested: &Receiver<Vec<PageIndex>>,
) -> io::Result<()> {
    const COPY_BUDGET: u64 = 2 * 1024 * 1024 * 1024;
    const PAGE_LIMIT: usize = 100_000;
    let mut bridge = preview_bridge(resources, sources, cancel)?;
    let mut documents = Vec::with_capacity(sources.len());
    let mut available = Vec::new();
    let mut bytes = 0_u64;
    for (index, source) in sources.iter().enumerate() {
        if bytes.saturating_add(source.stamp.size) > COPY_BUDGET {
            return Err(io::Error::other(
                "Превышен лимит временных копий предпросмотра",
            ));
        }
        let document = PreviewDocument::open(&mut bridge, source, cancel)?;
        bytes = bytes.saturating_add(document.bytes);
        if bytes > COPY_BUDGET || available.len().saturating_add(document.pages) > PAGE_LIMIT {
            return Err(io::Error::other("Превышен лимит объёма предпросмотра"));
        }
        available.extend((0..document.pages).map(|page| (index, page)));
        documents.push(document);
    }
    send(sender, PreviewEvent::Layout(available), cancel)?;
    let mut pending = Vec::new().into_iter();
    loop {
        cancel.checkpoint()?;
        if let Ok(pages) = requested.try_recv() {
            pending = pages.into_iter();
        }
        let Some(index) = pending.next() else {
            match requested.recv_timeout(Duration::from_millis(50)) {
                Ok(pages) => pending = pages.into_iter(),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
            continue;
        };
        if let Some(document) = documents.get(index.0).filter(|doc| index.1 < doc.pages) {
            verify(&sources[index.0])?;
            let page = document.thumbnail(&mut bridge, index, cancel)?;
            verify(&sources[index.0])?;
            send(sender, PreviewEvent::Page(page), cancel)?;
        }
    }
}

fn render_documents(
    bridge: &mut CraftBridge<impl CraftRunner>,
    documents: &[Source],
    cancel: &Cancellation,
    sender: &SyncSender<PreviewEvent>,
) -> io::Result<()> {
    for (index, source) in documents.iter().enumerate() {
        let document = PreviewDocument::open(bridge, source, cancel)?;
        for page in 0..document.pages {
            cancel.checkpoint()?;
            verify(source)?;
            let page = document.thumbnail(bridge, (index, page), cancel)?;
            verify(source)?;
            send(sender, PreviewEvent::Page(page), cancel)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_reports_an_invalid_docx_before_looking_for_engines() {
        use multifora_platform::craft::InvalidDocx;

        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let path = scratch.path().join("empty.docx");
        fs::write(&path, []).unwrap();
        let document = Source::read(&path).unwrap();
        let resources = Resources {
            root: scratch.path().to_owned(),
            engine_cache: scratch.path().to_owned(),
        };
        let error = preview_bridge(resources, &[document], &Cancellation::default())
            .err()
            .expect("invalid DOCX must fail even without the engines installed");
        assert!(error.get_ref().is_some_and(|e| e.is::<InvalidDocx>()));
        assert!(error.to_string().contains("«empty.docx»"));
    }

    #[cfg(windows)]
    // Проверяет, что исходник можно удалить, пока движок держит открытой его копию для предпросмотра.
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

    // Проверяет выбор документа целиком в исходном порядке при выделенной одиночной странице.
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
    // Проверяет отказ при обнаружении изменённого исходного файла.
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
