from pathlib import Path

import pytest

from app.services.rename_transaction import rename_batch


@pytest.fixture
def original_files(tmp_path: Path) -> tuple[Path, Path]:
    first = tmp_path / "first.txt"
    second = tmp_path / "second.txt"
    first.write_bytes(b"first")
    second.write_bytes(b"second")
    return first, second


def test_rename_batch_swaps_names_without_losing_contents(original_files: tuple[Path, Path]) -> None:
    first, second = original_files
    completed = []
    successes, errors = rename_batch(
        [str(first), str(second)], [str(second), str(first)], on_done=completed.append
    )

    assert successes == [(0, str(second)), (1, str(first))]
    assert errors == []
    assert completed == [0, 1]
    assert first.read_bytes() == b"second"
    assert second.read_bytes() == b"first"
    assert set(first.parent.iterdir()) == {first, second}


def test_cancelling_after_first_target_restores_original_names(original_files: tuple[Path, Path]) -> None:
    first, second = original_files
    completed = []
    successes, errors = rename_batch(
        [str(first), str(second)],
        [str(second), str(first)],
        cancelled=lambda: bool(completed),
        on_done=completed.append,
    )

    assert completed == [0]
    assert successes == errors == []
    assert first.read_bytes() == b"first"
    assert second.read_bytes() == b"second"
    assert set(first.parent.iterdir()) == {first, second}


def test_target_occupied_mid_rename_rolls_back_without_overwriting(original_files: tuple[Path, Path]) -> None:
    first, second = original_files
    target = first.with_name("target.txt")

    def create_external_file(_index: int) -> None:
        target.write_bytes(b"external target")

    successes, errors = rename_batch(
        [str(first), str(second)], [str(second), str(target)], on_done=create_external_file
    )

    assert successes == []
    [(index, error)] = errors
    assert index == 1 and isinstance(error, FileExistsError)
    assert first.read_bytes() == b"first"
    assert second.read_bytes() == b"second"
    assert target.read_bytes() == b"external target"
    assert set(first.parent.iterdir()) == {first, second, target}


def test_blocked_rollback_reports_the_path_of_the_preserved_file(original_files: tuple[Path, Path]) -> None:
    first, second = original_files
    target = first.with_name("target.txt")

    def create_external_files(_index: int) -> None:
        first.write_bytes(b"external source")
        target.write_bytes(b"external target")

    successes, errors = rename_batch(
        [str(first), str(second)], [str(second), str(target)], on_done=create_external_files
    )

    assert [index for index, _ in errors] == [1, 0]
    assert all(isinstance(error, FileExistsError) for _, error in errors)
    [(index, preserved_path)] = successes
    preserved = Path(preserved_path)
    assert index == 0
    assert preserved.read_bytes() == b"first"
    assert first.read_bytes() == b"external source"
    assert second.read_bytes() == b"second"
    assert target.read_bytes() == b"external target"
    assert set(first.parent.iterdir()) == {first, second, target, preserved}
