"""Запуск официальных Craft CLI для Windows без открытия окон редакторов."""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
from collections.abc import Callable
from functools import cached_property
from pathlib import Path
from time import monotonic
from xml.etree import ElementTree as ET
from zipfile import BadZipFile

from app.infrastructure.app_data import _log_ignored_error
from app.infrastructure.assets import application_root
from app.integrations.craft.install import (
    BUNDLE_KEY_LENGTH,
    ENGINES,
    VERSION,
    EngineRelease,
    complete_engine_licenses,
    engine_licenses_missing,
    find_cli,
    install_engine,
    read_engine_releases,
    release_version,
)
from app.integrations.craft.install import CraftError as CraftError
from app.integrations.craft.pdf_docx import apply_rich_pdf_styles
from app.integrations.craft.pdf_docx_layout import apply_pdf_layout
from app.integrations.craft.releases import version_key


class CraftTimeoutError(CraftError, TimeoutError):
    """CLI не завершил команду за отведённое время."""


class CraftBridge:
    def __init__(self, root: Path | None = None, *, cache_root: Path | None = None):
        self.root = Path(root) if root is not None else application_root() / "engines"
        local_data = Path(os.environ.get("LOCALAPPDATA") or Path.home() / "AppData" / "Local")
        self.cache_root = Path(cache_root) if cache_root is not None else local_data / "Multifora" / "engines"

    @cached_property
    def _releases(self) -> dict[str, EngineRelease]:
        return read_engine_releases(self.root / "releases.json")

    def _cached_directory(self, engine: str) -> Path:
        return self.cache_root / engine / self._releases[engine].sha256

    def _installation(self, engine: str) -> tuple[Path | None, str | None]:
        if engine not in ENGINES:
            raise CraftError(f"Неизвестный движок: {engine}")
        bundled_cli = None
        bundled_version = None
        bundled = self.root / "bundled" / engine
        if bundled.is_dir():
            release = self._releases[engine]
            bundled_cli = find_cli(bundled / release.sha256[:BUNDLE_KEY_LENGTH], engine)
            if bundled_cli is not None:
                bundled_version = release_version(engine, release)

        updates = self.cache_root / engine / "releases"
        if updates.is_dir():
            versions = (path for path in updates.iterdir() if path.is_dir() and re.fullmatch(VERSION, path.name))
            for directory in sorted(versions, key=lambda path: version_key(path.name), reverse=True):
                if bundled_version is not None and version_key(directory.name) <= version_key(bundled_version):
                    break
                cli = find_cli(directory, engine)
                if cli is not None:
                    return cli, directory.name
        if bundled_cli is not None:
            return bundled_cli, bundled_version
        existing = find_cli(self.root / engine, engine)
        if existing is not None or not (self.cache_root / engine).is_dir():
            return existing, None
        cli = find_cli(self._cached_directory(engine), engine)
        return cli, release_version(engine, self._releases[engine]) if cli else None

    def _installed_cli(self, engine: str) -> Path | None:
        return self._installation(engine)[0]

    def inspect_installation(self, engine: str) -> tuple[Path | None, str | None]:
        cli, version = self._installation(engine)
        if cli is not None and version is None:
            version = self._cli_version(engine, cli)
        return cli, version

    def _cli_version(self, engine: str, cli: Path) -> str | None:
        try:
            stdout, stderr = self._execute_cli(engine, cli, "--version", timeout=5)
        except CraftError:
            return None
        match = re.search(rf"^{engine}-cli\s+({VERSION})(?=\s|$)", f"{stdout}\n{stderr}", re.MULTILINE)
        return match[1] if match else None

    def _repair_installed_licenses(
        self,
        engine: str,
        cli: Path,
        version: str | None,
        *,
        checkpoint: Callable[[], None],
        status: Callable[[str], None],
    ) -> None:
        checkpoint()
        try:
            if not engine_licenses_missing(cli, engine):
                return
            version = version or self._cli_version(engine, cli)
            checkpoint()
            if version is None:
                return
            status(f"Восстановление лицензионных файлов {engine}")
            complete_engine_licenses(cli, engine, version, checkpoint=checkpoint, repair=True)
        except (CraftError, OSError, UnicodeError) as error:
            checkpoint()
            _log_ignored_error(f"Восстановление лицензионных файлов {engine}", error)

    def install_release(
        self, engine: str, release: EngineRelease, *, checkpoint: Callable[[], None], status: Callable[[str], None]
    ) -> Path:
        checkpoint()
        if engine not in ENGINES:
            raise CraftError(f"Неизвестный движок: {engine}")
        version = release_version(engine, release)
        if version is None:
            raise CraftError(f"{engine}: неверный адрес официального выпуска.")
        installed, current = self.inspect_installation(engine)
        if installed is not None and current and version_key(current) >= version_key(version):
            self._repair_installed_licenses(engine, installed, current, checkpoint=checkpoint, status=status)
            return installed
        return install_engine(
            engine, release, self.cache_root / engine / "releases" / version, checkpoint=checkpoint, status=status
        )

    def exe_path(self, engine: str) -> Path:
        path = self._installed_cli(engine)
        if path is None:
            raise CraftError(
                f"{engine}: установите CLI через scripts\\engines\\install.bat {engine} или запустите конвертацию."
            )
        return path

    def ensure(self, engine: str, *, checkpoint: Callable[[], None], status: Callable[[str], None]) -> Path:
        path, version = self._installation(engine)
        if path is not None:
            self._repair_installed_licenses(engine, path, version, checkpoint=checkpoint, status=status)
            return path
        return install_engine(
            engine, self._releases[engine], self._cached_directory(engine), checkpoint=checkpoint, status=status
        )

    def available(self, engine: str) -> bool:
        try:
            return self._installed_cli(engine) is not None
        except CraftError:
            return False

    def require(self, engine):
        self.exe_path(engine)

    def _run(self, engine, *args, checkpoint=None):
        return self._execute_cli(engine, self.exe_path(engine), *args, checkpoint=checkpoint)

    @staticmethod
    def _execute_cli(
        engine: str, exe: Path, *args: object, timeout: int = 900, checkpoint: Callable[[], None] | None = None
    ) -> tuple[str, str]:
        command = [str(exe), *map(str, args)]
        if checkpoint is not None:
            checkpoint()
        try:
            with subprocess.Popen(
                command,
                cwd=exe.parent,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                encoding="utf-8",
                errors="replace",
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            ) as process:
                try:
                    deadline = monotonic() + timeout
                    while True:
                        if checkpoint is not None:
                            checkpoint()
                        remaining = deadline - monotonic()
                        if remaining <= 0:
                            raise subprocess.TimeoutExpired(command, timeout)
                        try:
                            interval = remaining if checkpoint is None else min(0.1, remaining)
                            stdout, stderr = process.communicate(timeout=interval)
                            break
                        except subprocess.TimeoutExpired:
                            if checkpoint is None:
                                raise
                    returncode = process.returncode
                finally:
                    if process.poll() is None:
                        process.kill()
        except subprocess.TimeoutExpired as error:
            raise CraftTimeoutError(f"{engine}: {error}") from error
        except OSError as error:
            raise CraftError(f"{engine}: {error}") from error
        if checkpoint is not None:
            checkpoint()
        if returncode:
            raise CraftError(f"{engine} (код {returncode}): {(stderr or stdout)[-8000:]}")
        return stdout, stderr

    def call(self, engine, op, *, checkpoint: Callable[[], None] | None = None, **params):
        if checkpoint is not None:
            checkpoint()
        self.require(engine)
        if "input" in params:
            params["input"] = str(Path(params["input"]).resolve(strict=True))
        if "inputs" in params:
            params["inputs"] = [str(Path(path).resolve(strict=True)) for path in params["inputs"]]
        if "output" not in params:
            return self._dispatch(engine, op, params, checkpoint=checkpoint)
        destination = Path(params["output"]).resolve()
        with tempfile.TemporaryDirectory(prefix=".craft-", dir=destination.parent) as directory:
            candidate = Path(directory) / destination.name
            result = self._dispatch(engine, op, {**params, "output": str(candidate)}, checkpoint=checkpoint)
            allow_empty = op in {"convert", "text"} and destination.suffix.lower() in {".txt", ".md"}
            if not candidate.is_file() or (not allow_empty and not candidate.stat().st_size):
                raise CraftError(f"{engine}: выходной файл не создан")
            if destination.exists() and destination.stat().st_size:
                raise CraftError(f"Файл уже существует: {destination}")
            if checkpoint is not None:
                checkpoint()
            os.replace(candidate, destination)
            return result

    @staticmethod
    def _script_warnings(result: tuple[str, str]) -> dict[str, str]:
        """Извлекает предупреждения из отчёта последовательности CLI-инструментов."""
        stdout, stderr = result
        try:
            report = json.loads(stdout)
        except (TypeError, ValueError):
            return CraftBridge._warnings(result)
        if not isinstance(report, dict) or not isinstance(report.get("steps"), list):
            return CraftBridge._warnings(result)
        if report.get("ok") is False:
            errors = [
                str(step.get("error"))
                for step in report["steps"]
                if isinstance(step, dict) and step.get("error")
            ]
            raise CraftError("\n".join(errors) or "PdfCraft: экспорт PDF в DOCX завершился ошибкой")

        warnings = [stderr.strip()] if "warning" in stderr.lower() else []
        for step in report["steps"]:
            if not isinstance(step, dict):
                continue
            if step.get("status") == "error":
                raise CraftError(str(step.get("error") or "PdfCraft: шаг экспорта завершился ошибкой"))
            values = step.get("result") or []
            if isinstance(values, dict):
                values = [values]
            for value in values:
                if not isinstance(value, dict):
                    continue
                for key in ("warnings", "importWarnings", "diagnostics"):
                    warning = value.get(key)
                    if warning:
                        warnings.extend(map(str, warning) if isinstance(warning, list) else [str(warning)])
        return {"warnings": "\n".join(warnings)} if warnings else {}

    def _export_pdf_to_docx(
        self, source: str, output: str, run: Callable[..., tuple[str, str]]
    ) -> dict[str, str]:
        """Экспортирует DOCX, восстанавливая абзацы и геометрию из исходного PDF."""
        with tempfile.TemporaryDirectory(prefix="multifora-pdf-to-docx-") as directory:
            export_script = Path(directory) / "export.json"
            export_steps = [
                {"tool": "doc_open", "args": {"path": source}},
                {"tool": "doc_export_office", "args": {"doc": 1, "path": output}},
                {"tool": "text_extract", "args": {"doc": 1, "format": "html"}},
            ]
            export_script.write_text(json.dumps(export_steps, ensure_ascii=False), encoding="utf-8")
            try:
                stdout, stderr = run("run", "--script", export_script, "--report")
            except CraftError as error:
                if not Path(output).is_file() or not Path(output).stat().st_size:
                    raise
                return {
                    "warnings": (
                        "Базовый DOCX создан, но PdfCraft не смог извлечь текст и оформление "
                        f"исходного PDF: {error}"
                    )
                }

            report = json.loads(stdout)
            warnings = self._script_warnings((stdout, stderr)).get("warnings", "")

            def step_value(data: dict, tool: str, occurrence: int = 0):
                matches = [step for step in data.get("steps", []) if step.get("tool") == tool]
                if occurrence >= len(matches):
                    return None
                value = matches[occurrence].get("result")
                if isinstance(value, list):
                    return value[0] if value else None
                return value if isinstance(value, dict) else None

            opened = step_value(report, "doc_open")
            extracted = step_value(report, "text_extract")
            page_count = opened.get("pages", 0) if isinstance(opened, dict) else 0
            try:
                page_count = int(page_count)
            except (TypeError, ValueError):
                page_count = 0

            layout_pages = []
            layout_warning = ""
            if 0 < page_count <= 200:
                layout_script = Path(directory) / "layout.json"
                layout_steps = [{"tool": "doc_open", "args": {"path": source}}]
                for page in range(1, page_count + 1):
                    layout_steps.extend(
                        [
                            {"tool": "text_paragraphs", "args": {"doc": 1, "page": page}},
                            {"tool": "text_lines", "args": {"doc": 1, "page": page}},
                        ]
                    )
                layout_steps.append({"tool": "doc_close", "args": {"doc": 1}})
                layout_script.write_text(
                    json.dumps(layout_steps, ensure_ascii=False), encoding="utf-8"
                )
                try:
                    layout_stdout, layout_stderr = run("run", "--script", layout_script, "--report")
                    layout_report = json.loads(layout_stdout)
                    layout_warning = self._script_warnings(
                        (layout_stdout, layout_stderr)
                    ).get("warnings", "")
                    for page in range(1, page_count + 1):
                        paragraph_result = step_value(layout_report, "text_paragraphs", page - 1)
                        line_result = step_value(layout_report, "text_lines", page - 1)
                        if (
                            not isinstance(paragraph_result, dict)
                            or not isinstance(line_result, dict)
                            or not isinstance(paragraph_result.get("paragraphs"), list)
                            or not isinstance(line_result.get("lines"), list)
                        ):
                            layout_pages = []
                            layout_warning = (
                                f"PdfCraft не вернул геометрию текста для страницы {page}; "
                                "будет использован базовый экспорт."
                            )
                            break
                        layout_pages.append(
                            {
                                "page": page,
                                "paragraphs": paragraph_result["paragraphs"],
                                "lines": line_result["lines"],
                            }
                        )
                except (CraftError, ValueError, TypeError, KeyError) as error:
                    layout_pages = []
                    layout_warning = f"Не удалось получить геометрию PDF: {error}"
            elif page_count > 200:
                layout_warning = (
                    "Для документов длиннее 200 страниц восстановление точной геометрии пропущено; "
                    "использован базовый экспорт."
                )

            if isinstance(extracted, dict) and isinstance(extracted.get("pages"), list):
                try:
                    if layout_pages:
                        layout_result = apply_pdf_layout(
                            Path(output),
                            extracted["pages"],
                            layout_pages,
                            html_truncated=bool(extracted.get("html_truncated")),
                        )
                    else:
                        layout_result = {"applied": False, "warnings": layout_warning}
                    if layout_result.get("applied"):
                        styled_warnings = str(layout_result.get("warnings") or "")
                    else:
                        fallback = apply_rich_pdf_styles(Path(output), extracted["pages"])
                        styled_warnings = "\n".join(
                            part
                            for part in (
                                str(layout_result.get("warnings") or ""),
                                fallback.get("warnings", ""),
                            )
                            if part
                        )
                except (OSError, ValueError, BadZipFile, ET.ParseError) as error:
                    try:
                        fallback = apply_rich_pdf_styles(Path(output), extracted["pages"])
                        styled_warnings = "\n".join(
                            part
                            for part in (
                                f"Не удалось полностью восстановить геометрию: {error}",
                                fallback.get("warnings", ""),
                            )
                            if part
                        )
                    except (OSError, ValueError, BadZipFile, ET.ParseError) as fallback_error:
                        styled_warnings = (
                            "Базовый DOCX создан, но дополнительное оформление не применено: "
                            f"{fallback_error}"
                        )
                if styled_warnings:
                    warnings = "\n".join(part for part in (warnings, styled_warnings) if part)
            else:
                warnings = "\n".join(
                    part
                    for part in (
                        warnings,
                        "DOCX создан, но PdfCraft не вернул данные о форматировании текста.",
                    )
                    if part
                )
            if layout_warning and layout_pages:
                warnings = "\n".join(part for part in (warnings, layout_warning) if part)
            return {"warnings": warnings} if warnings else {}

    def _dispatch(self, engine, op, params, *, checkpoint=None):
        source, output = params.get("input"), params.get("output")
        extension = Path(output or "").suffix.lower()

        def run(*args):
            return self._run(engine, *args, checkpoint=checkpoint)

        if engine == "pdfcraft" and op == "export_docx":
            return self._export_pdf_to_docx(source, output, run)

        if op == "page_count" and engine in {"wordcraft", "deckcraft", "pdfcraft"}:
            data = json.loads(run("info", source)[0])
            count = data.get("slides") if engine == "deckcraft" else data.get("pages", data.get("page_count"))
            if isinstance(count, list):
                count = len(count)
            if type(count) is not int or count < 1:
                raise CraftError(f"{engine}: неизвестный формат ответа info")
            return {"pages": count}
        if op == "convert":
            if engine == "wordcraft" and extension == ".pdf":
                return self._warnings(run("convert", source, output, "--strict"))
            if engine in {"wordcraft", "deckcraft", "gridcraft", "photocraft"}:
                return self._warnings(run("convert", source, output))
        if op == "render":
            page = params["page"]
            if engine == "wordcraft":
                return self._warnings(run("render", source, output, "--page", page + 1, "--strict"))
            if engine == "deckcraft":
                return self._warnings(run("render", source, "--slide", page, output))
            if engine == "pdfcraft":
                return self._warnings(
                    run("render", source, "--page", page + 1, "--dpi", params.get("dpi", 144), "--out", output)
                )
        if engine == "wordcraft" and op == "merge":
            paths = params["inputs"]
            args = ["run", "--file", paths[0]]
            for path in paths[1:]:
                args.extend(
                    (
                        "--cmd",
                        "caret.docEnd={}",
                        "--cmd",
                        "insert.pageBreak={}",
                        "--cmd",
                        "insert.textFromFile=" + json.dumps({"path": path}, ensure_ascii=False),
                    )
                )
            run(*args, "--save", output)
            return {"warnings": "Проверьте колонтитулы, секции и разбивку страниц."}
        if engine == "deckcraft" and op == "sample":
            return self._warnings(run("run", "--sample", "--save", output))
        if engine == "photocraft" and op == "compress":
            args = ["convert", source, output]
            if "quality" in params:
                args.extend(("--quality", str(params["quality"])))
            if extension in {".tif", ".tiff"}:
                args.extend(("--tiff-compression", "zip", "--tiff-layers"))
            return self._warnings(run(*args))
        if engine == "pdfcraft":
            if op == "text":
                stdout, stderr = run("text", source)
                Path(output).write_text(stdout, encoding="utf-8")
                return self._warnings(("", stderr))
            if op == "extract":
                pages = ",".join(str(page + 1) for page in params["pages"])
                return self._warnings(run("extract", source, "--pages", pages, "--out", output))
            if op == "merge":
                paths, order = params["inputs"], params.get("page_order") or []
                with tempfile.TemporaryDirectory() as directory:
                    if order:
                        chunks = []
                        for number, (source_index, page) in enumerate(order):
                            part = str(Path(directory) / f"{number}.pdf")
                            run("extract", paths[source_index], "--pages", page + 1, "--out", part)
                            chunks.append(part)
                        paths = chunks
                    if len(paths) == 1:
                        shutil.copyfile(paths[0], output)
                        return {}
                    return self._warnings(run("combine", *paths, "--out", output))
            if op == "compress":
                return self._compress_pdf(source, output, params.get("method", "auto"), run)
        raise CraftError(f"{engine}: операция {op} не поддерживается")

    @staticmethod
    def _warnings(result):
        stdout, stderr = result
        try:
            report = json.loads(stdout)
        except (TypeError, ValueError):
            report = None
        warnings = [stderr.strip()] if "warning" in stderr.lower() else []
        if isinstance(report, dict):
            for key in ("warnings", "importWarnings", "diagnostics"):
                value = report.get(key)
                if value:
                    warnings.extend(map(str, value) if isinstance(value, list) else [str(value)])
        return {"warnings": "\n".join(warnings)} if warnings else {}

    def _compress_pdf(self, source, output, method, run):
        with tempfile.TemporaryDirectory() as directory:
            if method in {"quality", "optimize"}:
                compression = "zip" if method == "quality" else "retain"
                options = {
                    "doc": 1,
                    "path": output,
                    "color": {"downsample": False, "compression": compression},
                    "gray": {"downsample": False, "compression": compression},
                    "mono": {"downsample": False, "compression": "retain"},
                    "merge_fragments": False,
                    "discard_thumbnails": False,
                    "discard_alternate_images": False,
                    "remove_invalid_links": False,
                    "remove_unreferenced_dests": False,
                }
                script = Path(directory) / "optimize.json"
                script.write_text(
                    json.dumps(
                        [
                            {"tool": "doc_open", "args": {"path": source}},
                            {"tool": "doc_optimize", "args": options},
                        ]
                    ),
                    encoding="utf-8",
                )
                return self._warnings(run("run", "--script", script, "--report"))
            run(
                "batch",
                source,
                "--steps",
                "optimize",
                "--out-dir",
                directory,
                "--stop-on-error",
                "--ppi",
                96 if method == "max" else 150,
                "--quality",
                45 if method == "max" else 60,
            )
            files = list(Path(directory).rglob("*.pdf"))
            if len(files) != 1:
                raise CraftError("PdfCraft: не найден единственный результат оптимизации")
            shutil.copyfile(files[0], output)
            return {}


bridge = CraftBridge()
