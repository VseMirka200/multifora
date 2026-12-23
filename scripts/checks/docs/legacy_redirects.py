"""Сохраняет адреса страниц mdBook после перехода на MkDocs."""

import json
from html import escape
from pathlib import PurePosixPath

from mkdocs.structure.files import File
from mkdocs.utils import get_relative_url


def on_files(files, *, config):
    """Добавляет перенаправления с учётом режима адресов сайта."""
    home = "./" if config.use_directory_urls else "index.html"
    redirects = {
        "README.html": home,
        "toc.html": home,
        "guide/README.html": f"{home}#tasks",
        "guide/index.html": f"{home}#tasks",
    }

    for page in files.documentation_pages():
        if page.name == "index":
            continue
        stem = PurePosixPath(page.src_uri).with_suffix("")
        if config.use_directory_urls:
            alias = stem.with_name(stem.name + ".html")
        else:
            alias = stem / "index.html"
        redirects[alias.as_posix()] = page.url

    for source, target in redirects.items():
        path, _, fragment = target.partition("#")
        relative = get_relative_url(path, source)
        default_hash = f"#{fragment}" if fragment else ""
        fallback = escape(relative + default_hash, quote=True)
        canonical = config.site_url.rstrip("/") + "/" + target.removeprefix("./")
        content = f"""<!doctype html>
<html lang="ru">
<head>
  <meta charset="utf-8">
  <title>Страница переехала</title>
  <link rel="canonical" href="{escape(canonical, quote=True)}">
  <script>
    const target = new URL({json.dumps(relative)}, location.href);
    target.search = location.search;
    target.hash = location.hash || {json.dumps(default_hash)};
    location.replace(target);
  </script>
  <noscript><meta http-equiv="refresh" content="0; url={fallback}"></noscript>
</head>
<body><a href="{fallback}">Открыть страницу</a></body>
</html>
"""
        files.append(File.generated(config, source, content=content))
