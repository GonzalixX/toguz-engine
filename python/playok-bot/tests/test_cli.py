"""Option building and CLI surface."""

import argparse
import subprocess
import sys
from pathlib import Path

import playok_bot as pb

HERE = Path(__file__).resolve().parents[1]


def ns(**extra):
    base = dict(repetition_draw=False, net="n.safetensors", book="", tb="", long_net="", threads=0, tree_mb=0, opt=None)
    base.update(extra)
    return argparse.Namespace(**base)


def test_options_pin_files_and_repetition_off():
    o = pb.build_options(ns())
    assert o["RepetitionDraw"] == "false"
    assert o["BookFile"] == "" and o["TbPath"] == "" and o["LongNetFile"] == ""
    assert o["NetFile"].endswith("n.safetensors")
    assert "Threads" not in o and "TreeMB" not in o


def test_options_threads_and_opt():
    o = pb.build_options(ns(threads=4, opt=["Hash=64"], repetition_draw=True))
    assert o["Threads"] == "4" and o["Hash"] == "64" and o["RepetitionDraw"] == "true"


def test_help_works_without_browser():
    r = subprocess.run([sys.executable, str(HERE / "playok_bot.py"), "--help", "--nick", "x"], capture_output=True, text=True)
    assert r.returncode == 0 and "--spectate" in r.stdout
