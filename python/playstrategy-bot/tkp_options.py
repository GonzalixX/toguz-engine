"""TKP engine options shared by the platform bots and the 9qum match runner.

Every file option is pinned explicitly (an empty value switches the feature
off), so a run never depends on the engine's own discovery of ``data/``.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path


def build_options(args: argparse.Namespace) -> dict[str, str]:
    """TKP options from the common CLI namespace: ``repetition_draw``,
    ``net``, ``book``, ``tb``, ``long_net``, ``threads``, ``tree_mb`` (0 =
    leave the engine's automatic value) and ``opt`` (``Name=Value`` list)."""
    options = {"RepetitionDraw": "true" if args.repetition_draw else "false"}
    for name, value in (
        ("NetFile", args.net),
        ("BookFile", args.book),
        ("TbPath", args.tb),
        ("LongNetFile", args.long_net),
    ):
        options[name] = str(Path(value).resolve()) if value else ""
    if args.threads:
        options["Threads"] = str(args.threads)
    if args.tree_mb:
        options["TreeMB"] = str(args.tree_mb)
    for item in args.opt or []:
        name, _, value = item.partition("=")
        if not value:
            sys.exit(f"--opt expects Name=Value, got {item!r}")
        options[name] = value
    return options
