from __future__ import annotations

from collections.abc import Sequence

from app.domain.file_models import OperationFile
from app.domain.operation_requests import OperationRequest, RenameRequest

from .operation_worker import OperationWorker


def create_worker_for_request(request: OperationRequest, sources: Sequence[OperationFile]) -> OperationWorker:
    """Создаёт рабочий поток по виду операции и проверяет входные файлы переименования."""
    if isinstance(request, RenameRequest):
        from .rename_worker import RenameWorker

        names = dict(request.pairs)
        if (
            len(names) != len(request.pairs)
            or len(sources) != len(names)
            or {source.path for source in sources} != names.keys()
        ):
            raise ValueError("Файлы переименования не соответствуют запросу")
        worker = RenameWorker()
        worker.set_rename(sources, [names[source.path] for source in sources])
        return worker
    from .craft_worker import CraftWorker

    return CraftWorker(request, sources)
