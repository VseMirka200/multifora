"""Собирает приложение с ресурсами и необходимыми библиотеками Qt."""

from pathlib import Path

from PyInstaller.utils.hooks import copy_metadata

# SPECPATH указывает на scripts/build, а ресурсы берём из корня репозитория.
root = Path(SPECPATH).resolve().parents[1]  # noqa: F821
assets = root / "assets"

excluded_qt_runtime_binaries = {
    "qpdf.dll",
    "qtvirtualkeyboardplugin.dll",
    "qt6pdf.dll",
    "qt6virtualkeyboard.dll",
    "qt6quick.dll",
    "qt6qml.dll",
    "qt6qmlmeta.dll",
    "qt6qmlmodels.dll",
    "qt6qmlworkerscript.dll",
}

# PyInstaller предоставляет классы сборки в пространстве имён spec-файла.
a = Analysis(  # noqa: F821
    [str(root / "multifora_start.py")],
    pathex=[str(root)],
    binaries=[],
    datas=[
        (str(root / "engines/releases.json"), "engines"),
        (str(assets / "icon.ico"), "assets"),
        (str(assets / "ui"), "assets/ui"),
        (str(root / "LICENSE"), "licenses"),
        (str(root / "licenses/Multifora-and-ArtCraft.txt"), "licenses"),
        (str(root / "licenses/craft"), "licenses/craft"),
        *copy_metadata("Pillow"),
    ],
    hiddenimports=["PySide6.support.deprecated"],
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=["PyQt6", "PyQt5", "PySide2", "tkinter", "_tkinter"],
    noarchive=False,
    optimize=0,
)
a.binaries = [
    binary
    for binary in a.binaries
    if binary[0].replace("\\", "/").rsplit("/", 1)[-1].lower() not in excluded_qt_runtime_binaries
]
pyz = PYZ(a.pure)  # noqa: F821

exe = EXE(  # noqa: F821
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name="Multifora",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,
    console=False,
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    icon=[str(assets / "icon.ico")],
)
coll = COLLECT(  # noqa: F821
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=False,
    name="Multifora",
)
