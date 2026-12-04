"""Устанавливает Craft CLI. Без аргументов устанавливает все движки."""

import argparse
import sys

from app.integrations.craft.bridge import CraftError, bridge
from app.integrations.craft.install import ENGINES


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engines", nargs="+", choices=ENGINES)
    args = parser.parse_args(sys.argv[1:] or ENGINES)

    exit_code = 0
    for engine in dict.fromkeys(args.engines):
        try:
            path = bridge.ensure(engine, checkpoint=lambda: None, status=print)
        except CraftError as error:
            print(f"Ошибка установки {engine}: {error}", file=sys.stderr)
            exit_code = 1
            continue
        print(f"{engine}: {path}")
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
