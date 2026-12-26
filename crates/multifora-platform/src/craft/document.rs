use std::{fmt, fs::File, io, path::Path};

#[derive(Debug)]
pub struct InvalidDocx(String);

impl fmt::Display for InvalidDocx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Не удалось прочитать «{}» как DOCX. Файл может быть повреждён, защищён паролем или сохранён в другом формате. Откройте исходный документ в Word и сохраните его как DOCX без пароля.",
            self.0
        )
    }
}

impl std::error::Error for InvalidDocx {}

pub fn validate_docx_package(path: &Path) -> io::Result<()> {
    let invalid = || {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        io::Error::new(io::ErrorKind::InvalidData, InvalidDocx(name.into_owned()))
    };
    match zip::ZipArchive::new(File::open(path)?) {
        Ok(package)
            if package.index_for_name("[Content_Types].xml").is_some()
                && package.index_for_name("_rels/.rels").is_some() =>
        {
            Ok(())
        }
        Err(zip::result::ZipError::Io(error))
            if !matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData
            ) =>
        {
            Err(error)
        }
        _ => Err(invalid()),
    }
}
