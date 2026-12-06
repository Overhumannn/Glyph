"""Measure process creation to the first document frame on a private Windows desktop."""
import argparse
import json
from pathlib import Path
import tempfile

from measure_windows import Desktop, Session, ms, quant, records, until


def first_document_frame(trace, scene):
    shown = False
    for category, tick, _ in records(trace):
        if category == scene:
            shown = True
        if shown and category == "frame":
            return tick
    return None


def measure(executable, document, directory, desktop, runs):
    samples = []
    scene = "pdf" if document.suffix.lower() == ".pdf" else "editor"
    trace = directory / "open.log"
    for _ in range(runs):
        trace.unlink(missing_ok=True)
        app = Session(executable, directory, [document], {"GLYPH_PERF_FILE": str(trace)}, desktop=desktop)
        try:
            app.find()
            frame = until(lambda: first_document_frame(trace, scene), seconds=60)
            samples.append(round(ms(frame - app.start_qpc), 2))
        finally:
            app.finish()
    return {"format": document.suffix.lower(), "bytes": document.stat().st_size,
            "samples_ms": samples, "summary_ms": quant(samples)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="a release Glyph.exe built with perf-probes")
    parser.add_argument("documents", nargs="+", type=Path)
    parser.add_argument("--runs", type=int, default=5)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    with tempfile.TemporaryDirectory(prefix="glyph-open-") as temporary, Desktop() as desktop:
        results = [measure(args.exe.resolve(), path.resolve(), Path(temporary), desktop, args.runs)
                   for path in args.documents]
    print(json.dumps(results, indent=2))
