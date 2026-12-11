use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd, html};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

struct Page {
    markdown: String,
    title: String,
    anchors: BTreeSet<String>,
}

fn markdown(text: &str) -> Parser<'_> {
    Parser::new_ext(
        text,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES,
    )
}

fn headings(events: &mut [Event<'_>]) -> (String, BTreeSet<String>) {
    let mut title = None;
    let mut anchors = BTreeSet::new();
    let mut heading: Option<(usize, String)> = None;
    for index in 0..events.len() {
        match &events[index] {
            Event::Start(Tag::Heading { .. }) => heading = Some((index, String::new())),
            Event::Text(text) | Event::Code(text) if heading.is_some() => {
                if let Some((_, name)) = &mut heading {
                    name.push_str(text);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                let Some((start, name)) = heading.take() else {
                    continue;
                };
                if let Event::Start(Tag::Heading { id, .. }) = &mut events[start] {
                    let base = id
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_else(|| slug(&name));
                    let mut unique = base.clone();
                    let mut suffix = 1;
                    while !anchors.insert(unique.clone()) {
                        unique = format!("{base}_{suffix}");
                        suffix += 1;
                    }
                    *id = Some(unique.into());
                }
                title.get_or_insert(name);
            }
            _ => {}
        }
    }
    (title.unwrap_or_else(|| "Мультифора".to_owned()), anchors)
}

fn slug(text: &str) -> String {
    let lower: String = text
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric() || ch.is_whitespace() || matches!(ch, '-' | '_'))
        .collect();
    lower
        .split(|ch: char| ch.is_whitespace() || ch == '-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn files(root: &Path, directory: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(directory))? {
        let entry = entry?;
        let path = directory.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files(root, &path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn route(path: &Path) -> PathBuf {
    if path
        .file_stem()
        .is_some_and(|stem| stem.eq_ignore_ascii_case("README"))
    {
        path.parent().unwrap_or_else(|| Path::new("")).to_owned()
    } else {
        path.with_extension("")
    }
}

fn web_path(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn normalize(path: &Path) -> Option<PathBuf> {
    let mut output = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(part) => output.push(part),
            Component::ParentDir if output.pop() => {}
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(output)
}

fn destination(
    source: &Path,
    link: &str,
    prefix: &str,
    pages: &BTreeMap<PathBuf, Page>,
    assets: &BTreeSet<PathBuf>,
) -> io::Result<String> {
    if link.starts_with('/')
        || link
            .split('/')
            .next()
            .is_some_and(|part| part.contains(':'))
    {
        return Ok(link.to_owned());
    }
    let (path, anchor) = link.split_once('#').unwrap_or((link, ""));
    let invalid = || io::Error::other(format!("{}: не найдена ссылка {link}", source.display()));
    let target = if path.is_empty() {
        source.to_owned()
    } else {
        normalize(&source.parent().unwrap_or_else(|| Path::new("")).join(path))
            .ok_or_else(invalid)?
    };
    if let Some(page) = pages.get(&target) {
        if !anchor.is_empty() && !page.anchors.contains(anchor) {
            return Err(invalid());
        }
        if path.is_empty() {
            return Ok(link.to_owned());
        }
        let route = web_path(&route(&target));
        let separator = if route.is_empty() { "" } else { "/" };
        let fragment = if anchor.is_empty() {
            String::new()
        } else {
            format!("#{anchor}")
        };
        return Ok(format!("{prefix}{route}{separator}{fragment}"));
    }
    if assets.contains(&target) {
        return Ok(format!("{prefix}{}", web_path(&target)));
    }
    Err(invalid())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn build(output: &Path) -> io::Result<()> {
    let root = Path::new("docs");
    let mut sources = Vec::new();
    files(root, Path::new(""), &mut sources)?;
    let mut pages = BTreeMap::new();
    let mut assets = BTreeSet::new();
    for source in sources {
        if source
            .extension()
            .is_some_and(|extension| extension == "md")
        {
            let source_text = fs::read_to_string(root.join(&source))?;
            let (title, anchors) = headings(&mut markdown(&source_text).collect::<Vec<_>>());
            pages.insert(
                source,
                Page {
                    markdown: source_text,
                    title,
                    anchors,
                },
            );
        } else {
            assets.insert(source);
        }
    }
    for (source, page) in &pages {
        let route = route(source);
        let prefix = if route.as_os_str().is_empty() {
            "./".to_owned()
        } else {
            "../".repeat(route.components().count())
        };
        let mut events: Vec<_> = markdown(&page.markdown).collect();
        headings(&mut events);
        for event in &mut events {
            if let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event {
                *dest_url = CowStr::from(destination(source, dest_url, &prefix, &pages, &assets)?);
            }
        }
        let mut body = String::new();
        html::push_html(&mut body, events.into_iter());
        let folder = output.join(route);
        fs::create_dir_all(&folder)?;
        let title = escape(&page.title);
        fs::write(
            folder.join("index.html"),
            format!(
                r#"<!doctype html>
<html lang="ru"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} — Мультифора</title><link rel="icon" href="{prefix}assets/multifora.ico">
<link rel="stylesheet" href="{prefix}documentation.css"></head><body>
<header><nav aria-label="Разделы сайта"><a href="{prefix}">Мультифора</a>
<a href="{prefix}guide/">Руководство</a><a href="{prefix}development/contributing/">Разработка</a>
<a href="{prefix}architecture/">Архитектура</a><a href="{prefix}user/feedback/">Обратная связь</a></nav></header>
<main>{body}</main></body></html>
"#
            ),
        )?;
    }
    for asset in assets {
        let target = output.join(&asset);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(root.join(asset), target)?;
    }
    fs::write(
        output.join("documentation.css"),
        include_str!("../../docs-site.css"),
    )?;
    Ok(())
}

fn main() -> io::Result<()> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("build/site"));
    build(&output)?;
    println!("{}", output.display());
    Ok(())
}
