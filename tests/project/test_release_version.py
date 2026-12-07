import runpy
from pathlib import Path

import pytest

_script = Path(__file__).resolve().parents[2] / ".github/scripts/release_version.py"
_helpers = runpy.run_path(str(_script))
select_release_tag = _helpers["select_release_tag"]
stamp_version = _helpers["stamp_version"]


@pytest.mark.parametrize(
    ("tags", "current_tags", "expected"),
    [
        (["v1.9.9", "v2.1.0-beta"], [], "v2.0.0"),
        (["v2.0.9", "v2.0.10"], [], "v2.0.11"),
        (["v2.0.9"], ["v2.0.9"], "v2.0.9"),
        (["v1.9.9"], ["v1.9.9"], "v2.0.0"),
        ([], [], "v2.0.0"),
    ],
)
def test_select_release_tag(tags, current_tags, expected):
    assert select_release_tag('APP_VERSION = "2.0.0"\n', tags, current_tags) == expected


def test_stamp_release_version_updates_the_installer_version_source():
    source = 'APP_DISPLAY_NAME = "Мультифора"\nAPP_VERSION = "2.0.0"\n'
    assert stamp_version(source, "v2.0.11") == source.replace("2.0.0", "2.0.11")
    with pytest.raises(ValueError, match=r"vX\.Y\.Z"):
        stamp_version(source, "v2.0.11-beta")
