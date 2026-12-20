use std::{fs, path::Path};

use multifora_core::{rename_plan::RenameInput, unicode::casefold};
use multifora_platform::{
    filesystem::AtomicOutput,
    paths::{absolute_path, normalized_path_key},
    rename::{execute_batch, inspect_plan, resolve_plan},
};

// Проверяет полное сопоставление регистра Unicode на символах, для которых приведения к нижнему регистру недостаточно.
#[test]
fn full_fold_not_just_lowercase() {
    for (value, expected) in [
        ("Straße", "strasse"),
        ("ẞ", "ss"),
        ("Σςσ", "σσσ"),
        ("İ", "i\u{307}"),
        ("ﬃ", "ffi"),
        ("Ꭰꭰ", "ᎠᎠ"),
        ("ᾈ", "ἀι"),
        ("ᾑ", "ἡι"),
        ("ᾩ", "ὡι"),
        ("ЁЛКА", "ёлка"),
        ("µ", "μ"),
    ] {
        assert_eq!(casefold(value), expected);
    }
    assert_ne!(casefold("é"), casefold("e\u{301}"));
}

// Проверяет стабильность ключей относительных путей и путей с Unicode.
#[test]
fn relative_and_unicode_paths_have_stable_keys() {
    let left = normalized_path_key(Path::new("folder/../Straße.TXT")).unwrap();
    let right = normalized_path_key(&std::env::current_dir().unwrap().join("STRASSE.txt")).unwrap();
    assert_eq!(left, right);
    assert!(absolute_path(Path::new("not\0valid")).is_err());
    assert_eq!(
        absolute_path(Path::new("")).unwrap(),
        std::env::current_dir().unwrap()
    );
}

#[cfg(windows)]
// Проверяет сопоставление путей с диском, сетевых UNC-путей и расширенной записи Windows.
#[test]
fn windows_unc_drive_and_verbatim_spelling() {
    for (left, right) in [
        (r"C:\A\..\B\File.TXT", r"c:/b/file.txt"),
        (
            r"\\SERVER\Share\folder\..\файл.txt",
            r"\\server\share\ФАЙЛ.TXT",
        ),
        (r"\\?\C:\Long\File.txt", r"C:\Long\FILE.TXT"),
        (r"\\?\UNC\server\share\long.txt", r"\\SERVER\SHARE\LONG.TXT"),
    ] {
        assert_eq!(
            normalized_path_key(Path::new(left)).unwrap(),
            normalized_path_key(Path::new(right)).unwrap(),
            "{left} != {right}"
        );
    }
    assert_ne!(
        normalized_path_key(Path::new(r"\\?\C:\dir\name.")).unwrap(),
        normalized_path_key(Path::new(r"C:\dir\name")).unwrap()
    );
}

#[cfg(unix)]
// Проверяет сохранение имён с некорректными последовательностями Unicode.
#[test]
fn non_unicode_names_are_not_lossy() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let a = std::path::PathBuf::from(OsString::from_vec(vec![b'a', 0xff]));
    let b = std::path::PathBuf::from(OsString::from_vec(vec![b'a', 0xfe]));
    assert_ne!(
        normalized_path_key(&a).unwrap(),
        normalized_path_key(&b).unwrap()
    );
}

// Проверяет переименование и публикацию по реальному длинному пути.
#[test]
fn real_long_path_rename_and_publish() {
    let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let mut folder = root.path().to_owned();
    for _ in 0..5 {
        folder = folder.join("long-folder-".repeat(5));
    }
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("Straße.txt");
    fs::write(&source, b"original").unwrap();
    let input = RenameInput {
        source: source.clone(),
        folder: folder.clone(),
        requested_name: "новое.txt".into(),
    };
    assert!(inspect_plan(std::slice::from_ref(&input))
        .unwrap()
        .is_empty());
    let targets = resolve_plan(&[input]).unwrap();
    let result = execute_batch(&[source], &targets, || false, |_| {}).unwrap();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(fs::read(&targets[0]).unwrap(), b"original");
    let output = folder.join("result.txt");
    let stage = AtomicOutput::new(&output).unwrap();
    fs::write(stage.path(), b"result").unwrap();
    stage.publish(false).unwrap();
    assert_eq!(fs::read(output).unwrap(), b"result");
}
