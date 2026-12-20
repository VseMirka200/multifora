# Проверка сайта документации

[verify_docs_links.ps1](verify_docs_links.ps1) проверяет внутренние ссылки, ресурсы и якоря в готовых HTML-страницах. [legacy_redirects.py](legacy_redirects.py) сохраняет адреса, опубликованные до перехода на Material for MkDocs.

```powershell
python -m mkdocs build
./scripts/checks/docs/verify_docs_links.ps1
```

Для сборки в отдельном каталоге передайте его через `-Site`. Те же проверки выполняет [docs.yml](../../../.github/workflows/docs.yml).
