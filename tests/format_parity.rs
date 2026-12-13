use multifora::formats::{Engine, Family, Route, route};
use std::collections::BTreeMap;

fn route_code(value: Option<Route>) -> u8 {
    match value {
        None => b'.',
        Some(Route::Convert(Engine::Word)) => b'W',
        Some(Route::Pages(Engine::Word)) => b'w',
        Some(Route::Convert(Engine::Pdf)) => b'P',
        Some(Route::Pages(Engine::Pdf)) => b'p',
        Some(Route::Text) => b'T',
        Some(Route::Convert(Engine::Grid)) => b'G',
        Some(Route::Convert(Engine::Deck)) => b'D',
        Some(Route::Pages(Engine::Deck)) => b'd',
        Some(Route::Convert(Engine::Photo)) => b'I',
        Some(Route::Convert(Engine::Vector)) => b'V',
        Some(Route::Pages(Engine::Vector)) => b'v',
        other => panic!("Неизвестный маршрут: {other:?}"),
    }
}

// Матрица получена выполнением route() из Python-версии ad13602.
// Проверяем и допустимые, и недопустимые пары для каждой категории.
#[test]
fn routes_match_python_baseline() {
    let mut lines = include_str!("fixtures/main_routes.txt").lines();
    let formats: Vec<_> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(formats.len(), 32);
    let mut rows = vec![BTreeMap::new(); 5];
    let mut group = 0;
    for line in lines {
        if let Some((source, codes)) = line.split_once(' ') {
            assert_eq!(codes.len(), formats.len());
            assert!(formats.contains(&source));
            assert!(rows[group].insert(source, codes.as_bytes()).is_none());
        } else {
            group = match line {
                "auto" => 0,
                "auto_document" => 1,
                "spreadsheet" => 2,
                "presentation" => 3,
                "auto_image" => 4,
                _ => panic!("Неизвестная категория: {line}"),
            };
        }
    }
    let families = [
        None,
        Some(Family::Document),
        Some(Family::Spreadsheet),
        Some(Family::Presentation),
        Some(Family::Image),
    ];
    let mut compared = 0;
    for (group, family) in families.into_iter().enumerate() {
        for &source in &formats {
            for (index, &target) in formats.iter().enumerate() {
                let expected = rows[group].get(source).map_or(b'.', |codes| codes[index]);
                assert_eq!(
                    route_code(route(source, target, family)),
                    expected,
                    "{family:?}: {source} -> {target}"
                );
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 5120);
}
