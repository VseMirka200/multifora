# Проверка сайта документации

[verify_docs_links.ps1](verify_docs_links.ps1) проверяет внутренние ссылки, ресурсы, якоря и цели перенаправлений в готовых HTML-страницах. [legacy_redirects.py](legacy_redirects.py) сохраняет адреса, опубликованные до перехода на Material for MkDocs.

```powershell
python -m mkdocs build --strict
./scripts/checks/docs/verify_docs_links.ps1
```

При сборке через `--site-dir` укажите тот же каталог в параметре `-Site`. [docs.yml](../../../.github/workflows/docs.yml) запускает проверку для GitHub Pages и локальной сборки. Инструкции по относительным ссылкам и предпросмотру есть в [руководстве разработчика](../../../docs/development/contributing.md#сайт-документации).
