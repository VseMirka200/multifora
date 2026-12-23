"""Добавляет раздел поддержки с главной страницы в навигацию сайта."""

from mkdocs.structure.nav import Link


def on_nav(nav, **kwargs):
    homepage = nav.homepage
    if homepage is not None:
        url = homepage.url or "./"
        nav.items.append(Link("Поддержать проект", f"{url}#support"))
