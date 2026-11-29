"""Устанавливает указанные Craft CLI в пользовательский кеш Multifora."""

import argparse
import sys

from core.craft_bridge import CraftError, bridge
from core.craft_install import ENGINES


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engines", nargs="+", choices=ENGINES)
    args = parser.parse_args()

    for engine in dict.fromkeys(args.engines):
        try:
            path = bridge.ensure(engine, checkpoint=lambda: None, status=print)
        except CraftError as error:
            print(error, file=sys.stderr)
            return 1
        print(f"{engine}: {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
