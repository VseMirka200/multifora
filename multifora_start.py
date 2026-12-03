"""Точка входа для запуска из исходников и сборки PyInstaller."""

import sys

from app import main

if __name__ == "__main__":
    main.main()
else:
    sys.modules[__name__] = main
