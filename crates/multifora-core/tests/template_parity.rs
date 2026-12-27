use jiff::civil::Date;
use multifora_core::{
    template_library::{
        delete_template, import_templates, matching_name, normalize_saved_templates,
        rename_template,
    },
    templates::{
        apply_case_mode, get_date_format, parse_custom_template, CaseMode, Metadata, MetadataField,
        RenameRule,
    },
};
use serde_json::json;

fn today() -> Date {
    Date::new(2026, 12, 3).unwrap()
}

fn render(rule: &str, data: serde_json::Value, name: &str, offset: usize) -> String {
    RenameRule::from_data(rule, data.as_object().unwrap())
        .unwrap()
        .render(name, true, offset, today(), &Metadata::new())
        .unwrap()
}

// Проверяет стандартные правила переименования и нумерацию.
#[test]
fn standard_rules_and_numbering() {
    for (rule, data, expected) in [
        ("Добавить текст", json!({}), "префикс_report.pdf"),
        (
            "Пользовательский шаблон",
            json!({"template":null}),
            "фото_003_2026-12-03_report.pdf",
        ),
        (
            "Нумерация с префиксом",
            json!({"start":"ошибка","step":null,"digits":false}),
            "фото_003.pdf",
        ),
        (
            "Добавить текст",
            json!({"position":"start","text":"pre_"}),
            "pre_report.pdf",
        ),
        (
            "Добавить текст",
            json!({"position":"end","text":"_post"}),
            "report_post.pdf",
        ),
        (
            "Удалить символы",
            json!({"position":"start","count":2}),
            "port.pdf",
        ),
        (
            "Удалить символы",
            json!({"position":"end","count":2}),
            "repo.pdf",
        ),
        (
            "Удалить символы",
            json!({"position":"end","count":9}),
            "report.pdf",
        ),
        (
            "Удалить определенный текст",
            json!({"remove_text":"re"}),
            "port.pdf",
        ),
        (
            "Заменить текст другим",
            json!({"find":"pdf","replace":"doc"}),
            "report.doc",
        ),
        (
            "Изменить регистр",
            json!({"case_mode":"upper"}),
            "REPORT.pdf",
        ),
        (
            "Дата в начале названия",
            json!({"date_format":0}),
            "2026-12-03_report.pdf",
        ),
        (
            "Дата в начале названия",
            json!({"date_format":1}),
            "03-12-2026_report.pdf",
        ),
        (
            "Дата в начале названия",
            json!({"date_format":2}),
            "20261203_report.pdf",
        ),
        (
            "Простая нумерация",
            json!({"start":1,"step":2,"digits":3,"separator":"_"}),
            "005_report.pdf",
        ),
        (
            "Нумерация с префиксом",
            json!({"start":1,"step":2,"digits":3,"prefix":"фото_"}),
            "фото_005.pdf",
        ),
        (
            "Нумерация с датой",
            json!({"start":1,"step":2,"digits":3,"date_format":1}),
            "03-12-2026_005.pdf",
        ),
    ] {
        assert_eq!(render(rule, data, "report.pdf", 2), expected, "{rule}");
    }
}

// Проверяет поддержку всех форматов даты в правилах и масках.
#[test]
fn all_date_formats_work_in_rules_and_masks() {
    let formats = [
        ("2026-12-03", ""),
        ("03-12-2026", ":dmy"),
        ("20261203", ":compact"),
        ("[2026-12-03]", ":bracketed"),
        ("03_12_2026", ":dmy_underscore"),
        ("03.12.2026", ":dmy_dot"),
        ("2026.12.03", ":ymd_dot"),
    ];
    for (index, (prefix, spec)) in formats.into_iter().enumerate() {
        let data = json!({"date_format": index});
        assert_eq!(
            render("Дата в начале названия", data.clone(), "report.pdf", 0),
            format!("{prefix}_report.pdf")
        );
        assert_eq!(
            render("Нумерация с датой", data, "report.pdf", 0),
            format!("{prefix}_001.pdf")
        );
        let mask = format!("{{date{spec}}}_{{created{spec}}}_{{name}}");
        let template = parse_custom_template(&mask).unwrap();
        let metadata = Metadata::from([(MetadataField::Created, "2026-12-03".into())]);
        assert_eq!(
            template
                .render_item("report.pdf", true, 0, today(), &metadata)
                .unwrap(),
            format!("{prefix}_{prefix}_report.pdf")
        );
    }
}

// Проверяет преобразование регистра символов Unicode в разных режимах.
#[test]
fn unicode_case_modes() {
    for (mode, expected) in [
        (CaseMode::Lower, "my file"),
        (CaseMode::Upper, "MY FILE"),
        (CaseMode::Title, "My File"),
        (CaseMode::Sentence, "My file"),
        (CaseMode::Swap, "MY file"),
    ] {
        assert_eq!(apply_case_mode("my FILE", mode), expected);
    }
    assert_eq!(
        apply_case_mode("__01_ёЛКА и ДОГОВОР", CaseMode::Sentence),
        "__01_Ёлка и договор"
    );
    assert_eq!(apply_case_mode("ß ǆ ΟΣ", CaseMode::Title), "Ss ǅ Ος");
    assert_eq!(apply_case_mode("ΟΣ ǅ", CaseMode::Swap), "ος ǅ");
    assert_eq!(get_date_format("ГГГГММДД (20240115)"), "%Y%m%d");
    assert_eq!(get_date_format("UNKNOWN"), "%Y-%m-%d");
}

// Проверяет пользовательские поля, экранирование и несколько числовых подстановок в маске.
#[test]
fn custom_fields_escaping_and_multiple_numbers() {
    let template = parse_custom_template("снимок_{num:04d,start=10,step=2}_{name}.{ext}").unwrap();
    assert_eq!((template.numbering.start, template.numbering.step), (10, 2));
    assert_eq!(
        template
            .render_item("img{date}.jpg", true, 0, today(), &Metadata::new())
            .unwrap(),
        "снимок_0010_img{date}.jpg"
    );
    let template =
        parse_custom_template("{{{num:width=4,start=10,step=2}}}_{num}_{num:2d}_{name}").unwrap();
    assert_eq!(
        template
            .render_item("a.jpg", true, 2, today(), &Metadata::new())
            .unwrap(),
        "{0014}_0014_14_a.jpg"
    );
    let template =
        parse_custom_template("{num width=2,start=10:width=4,step=2}_{num}_{num:,}").unwrap();
    assert_eq!(
        template
            .render_item("a.jpg", true, 2, today(), &Metadata::new())
            .unwrap(),
        "0014_0014_014.jpg"
    );
    assert_eq!(
        parse_custom_template("{name}")
            .unwrap()
            .render_item("a.jpg.jpg", true, 0, today(), &Metadata::new())
            .unwrap(),
        "a.jpg.jpg"
    );
    assert_eq!(
        parse_custom_template("{name}")
            .unwrap()
            .render_item("folder.ext", false, 0, today(), &Metadata::new())
            .unwrap(),
        "folder.ext"
    );
}

// Проверяет подстановку метаданных и форматирование дат в пользовательских шаблонах.
#[test]
fn custom_metadata_and_date_formats() {
    let template = parse_custom_template(
        "{parent}_{size}_{date:dmy}_{num:1d}_{name:lower}_{name:upper}_{name:title}",
    )
    .unwrap();
    let metadata = Metadata::from([
        (MetadataField::Parent, "Archive".into()),
        (MetadataField::Size, "6".into()),
    ]);
    assert_eq!(
        template
            .render_item("First RECORD.txt", true, 1, today(), &metadata)
            .unwrap(),
        "Archive_6_03-12-2026_2_first record_FIRST RECORD_First Record.txt"
    );
    let template = parse_custom_template("{exif_date:compact}_{width}x{height}_{name}").unwrap();
    let metadata = Metadata::from([
        (MetadataField::ExifDate, "2024-02-03".into()),
        (MetadataField::Width, "16".into()),
        (MetadataField::Height, "9".into()),
    ]);
    assert_eq!(
        template
            .render_item("photo.jpg", true, 0, today(), &metadata)
            .unwrap(),
        "20240203_16x9_photo.jpg"
    );
    assert_eq!(template.metadata_fields.len(), 3);
    assert_eq!(
        parse_custom_template("{name}{exif_date:compact}")
            .unwrap()
            .render_item("note.txt", true, 0, today(), &Metadata::new())
            .unwrap(),
        "note.txt"
    );
}

// Проверяет, что некорректные маски приводят к ошибке.
#[test]
fn invalid_masks_are_not_silently_rendered() {
    for pattern in [
        "",
        "{неизвестно}",
        "{name",
        "{num:999999999d}",
        "{num:step=0}",
        "{name:bad}",
        "{size:compact}",
        "{name!r}",
        "}",
        "{num:fmt=00d}",
        "{num:digits=33}",
    ] {
        assert!(parse_custom_template(pattern).is_err(), "{pattern}");
    }
    assert!(parse_custom_template("{exif_date}")
        .unwrap()
        .render_item("a.txt", true, 0, today(), &Metadata::new())
        .is_err());
}

// Проверяет чтение старых шаблонов и сохранение порядка библиотеки.
#[test]
fn legacy_templates_and_library_order() {
    let mut templates = normalize_saved_templates(&json!({
        "Первый":{"type":"Добавить текст в конец","data":{"suffix":"_x"},"created":"2026-01-01"},
        "Straße":{"data":{"template":"{name}"}},
        "старый":{"type":"Unknown","data":{"test":1}},
        "wrong":{"type":"Нумерация","data":{"start":true,"step":2,"digits":999999999999i64}},
        "bad":{"type":42,"data":{}},
        " ":{"data":{"template":"{name}"}}
    }));
    assert_eq!(
        templates.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["Первый", "Straße", "старый", "wrong"]
    );
    assert_eq!(templates["Первый"]["type"], "Добавить текст");
    assert_eq!(
        templates["Первый"]["data"],
        json!({"position":"end","text":"_x"})
    );
    assert_eq!(templates["Straße"]["type"], "Пользовательский шаблон");
    assert_eq!(templates["wrong"]["data"], json!({"step":2}));
    assert_eq!(matching_name(&templates, " STRASSE "), Some("Straße"));
    import_templates(
        &mut templates,
        normalize_saved_templates(&json!({"STRASSE":{"data":{"template":"{num}"}}})),
    );
    assert!(templates.contains_key("STRASSE (2)"));
    assert!(!rename_template(&mut templates, "Первый", "strasse"));
    assert!(rename_template(&mut templates, "Первый", "Первый новый"));
    assert_eq!(templates.keys().next().unwrap(), "Первый новый");
    assert!(delete_template(&mut templates, "старый"));
}
