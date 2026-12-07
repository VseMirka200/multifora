"""Проверки результата операции и остановки рабочего потока Qt."""

import subprocess
import sys
from textwrap import dedent

from PySide6.QtCore import QEventLoop, QObject, QThread, QTimer, Slot
from PySide6.QtWidgets import QApplication, QProgressBar

from app.domain.file_models import FileItem, OperationFile
from app.domain.operation_requests import RenameRequest
from app.ui.operations.controller import OperationController, connect_operation_worker
from app.workers.factory import create_worker_for_request


class OperationReceiver(QObject):
    def __init__(self):
        super().__init__()
        self.controller = OperationController()
        self.loop = QEventLoop()
        self.progress_bar = QProgressBar()
        self.results = []
        self.events = []
        self.statuses = []
        self.errors = []

    @Slot(str)
    def on_worker_status(self, message):
        self.statuses.append(message)

    @Slot(str)
    def on_operation_error(self, message):
        self.errors.append(message)

    @Slot(object)
    def on_operation_finished(self, result):
        self.results.append(result)
        self.events.append(("result", QThread.currentThread()))

    @Slot()
    def _on_operation_thread_finished(self):
        self.events.append(("finished", QThread.currentThread()))
        self.loop.quit()

    def rename(self, source, target):
        request = RenameRequest(((str(source), target.name),))
        deadline = QTimer()
        deadline.setSingleShot(True)
        deadline.timeout.connect(self.loop.quit)
        assert self.controller.start(
            request,
            [FileItem(str(source))],
            can_start=lambda: True,
            connect=lambda worker: connect_operation_worker(self, worker),
        )
        deadline.start(5000)
        try:
            self.loop.exec()
            assert deadline.isActive(), "Не получен сигнал завершения рабочего потока"
        finally:
            deadline.stop()
            assert self.controller.worker.wait(5000)
        return self.controller.worker


def test_controller_delivers_results_before_thread_finish_and_disconnects_old_worker(tmp_path):
    app = QApplication.instance() or QApplication([])
    receiver = OperationReceiver()
    source, first, second = (tmp_path / name for name in ("before.txt", "first.txt", "second.txt"))
    source.write_bytes(b"preserved")
    try:
        old_worker = receiver.rename(source, first)
        new_worker = receiver.rename(first, second)
        assert new_worker is not old_worker
        assert receiver.events == [("result", app.thread()), ("finished", app.thread())] * 2
        assert [result.outcome for result in receiver.results] == ["success", "success"]
        assert [result.updated_files[0][1] for result in receiver.results] == [str(first), str(second)]
        assert receiver.progress_bar.value() == 100
        assert second.read_bytes() == b"preserved"
        assert not source.exists() and not first.exists()

        old_worker.status.emit("Сообщение от старого потока")
        old_worker.error.emit("Ошибка из старого потока")
        old_worker.result_ready.emit(receiver.results[0])
        app.processEvents()
        assert receiver.statuses == ["Переименование: before.txt", "Переименование: first.txt"]
        assert receiver.errors == []
        assert len(receiver.results) == 2
    finally:
        receiver.progress_bar.deleteLater()
        receiver.deleteLater()


def test_rename_worker_records_file_error_and_leaves_source_in_place(tmp_path, monkeypatch):
    source = tmp_path / "before.txt"
    source.write_bytes(b"original")
    request = RenameRequest(((str(source), "after.txt"),))
    worker = create_worker_for_request(request, [OperationFile.from_item(FileItem(str(source)))])
    monkeypatch.setattr(
        "app.workers.rename_worker.rename_batch",
        lambda *_args, **_kwargs: ([], [(0, PermissionError("Файл открыт другой программой"))]),
    )
    results = []
    worker.result_ready.connect(results.append)
    worker.run()

    result, = results
    assert result.outcome == "failed"
    assert result.errors[0]["path"] == str(source)
    assert result.errors[0]["retryable"] is True
    assert "Файл открыт другой программой" in result.errors[0]["message"]
    assert source.read_bytes() == b"original"
    assert not (tmp_path / "after.txt").exists()


def test_rename_worker_returns_invalid_plan_as_a_result(tmp_path):
    source = tmp_path / "before.txt"
    source.write_bytes(b"original")
    request = RenameRequest(((str(source), "invalid?.txt"),))
    worker = create_worker_for_request(request, [OperationFile.from_item(FileItem(str(source)))])
    results = []
    worker.result_ready.connect(results.append)
    worker.run()

    result, = results
    assert result.outcome == "failed"
    assert "Ошибка плана переименования" in result.errors[0]["message"]
    assert result.updated_files == []
    assert source.read_bytes() == b"original"


def test_release_smoke_receives_typed_worker_result(tmp_path):
    source = tmp_path / "before.txt"
    source.write_bytes(b"preserved")
    script = dedent("""
        import sys
        from pathlib import Path

        from PySide6.QtCore import QCoreApplication

        from app.domain.operation_requests import RenameRequest
        from app.diagnostics.release_smoke import _run_operation

        app = QCoreApplication([])
        source = Path(sys.argv[1])
        statuses = []
        _run_operation(RenameRequest(((str(source), "after.txt"),)), [source], statuses.append)
        assert any(source.name in status for status in statuses)
    """)
    process = subprocess.run(
        [sys.executable, "-c", script, str(source)],
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert process.returncode == 0, process.stdout + process.stderr
    assert not source.exists()
    assert (tmp_path / "after.txt").read_bytes() == b"preserved"
