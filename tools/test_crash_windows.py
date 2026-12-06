"""Kill and restart the real editor on a private desktop, then verify the recovered edit."""
import argparse
import json
from pathlib import Path
import tempfile
import time

from measure_windows import Desktop, Session, post, terminate, until, wait

SHORT_EDIT_RECOVERY_SECONDS = 1.0


def committed_text(root):
    generations = []
    for slot in root.glob("draft-*/*.json"):
        if slot.name not in ("a.json", "b.json"):
            continue
        try:
            data = json.loads(json.loads(slot.read_text(encoding="utf-8"))["payload"])
            text = "\n".join(json.loads((slot.parent / "objects" / key).read_text(encoding="utf-8"))["text"]
                             for key in data["blocks"])
            generations.append((data["generation"], text))
        except (OSError, ValueError, KeyError):
            continue
    return max(generations, default=(0, ""))[1]


def type_text(app, text):
    for char in text:
        post(app.hwnd, 0x102, ord(char), 1)
        time.sleep(0.016)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="glyph-kill-") as td, Desktop() as desktop:
        directory = Path(td)
        recovery = directory / "recovery"
        source = directory / "begin.txt"
        source.write_text("Initial content.", encoding="utf-8")
        first = Session(args.exe.resolve(), directory, [source], desktop=desktop)
        try:
            first.find()
            time.sleep(0.65)
            began = time.monotonic()
            type_text(first, "CheckpointA")
            until(lambda: "CheckpointA" in committed_text(recovery), seconds=3)
            seconds = time.monotonic() - began
            if not terminate(first.proc.process, 1) or wait(first.proc.process, 3000) != 0:
                raise RuntimeError("could not terminate the original process")
            if seconds > SHORT_EDIT_RECOVERY_SECONDS:
                raise AssertionError(f"short-edit recovery exceeded {SHORT_EDIT_RECOVERY_SECONDS}s: {seconds:.3f}s")
        finally:
            first.finish()
        second = Session(args.exe.resolve(), directory, desktop=desktop)
        try:
            second.find()
            time.sleep(0.65)
            type_text(second, "ContinuationB")
            until(lambda: "ContinuationB" in committed_text(recovery), seconds=3)
            result = committed_text(recovery)
            assert all(part in result for part in ["CheckpointA", "ContinuationB", "Initial content."])
            assert source.read_text(encoding="utf-8") == "Initial content."
        finally:
            second.finish()
        print(f"Forced termination and automatic restoration passed. First durable checkpoint observed in {seconds:.3f} s.")
