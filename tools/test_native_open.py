"""Check that a packaged editor opens a file and registers it in a fresh library."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor",type=Path)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="glyph-native-") as temp:
        stage=Path(temp)
        library=stage/"library.json"
        document=stage/"Smoke.txt"
        document.write_text("Glyph — Unicode 一",encoding="utf-8")
        process=subprocess.Popen([str(args.editor.resolve()),str(document)],env={**os.environ,"GLYPH_LIBRARY_PATH":str(library)})
        try:
            for _ in range(160):
                if process.poll() is not None:
                    raise RuntimeError(f"editor exited early: {process.returncode}")
                if library.exists() and document.name in json.dumps(json.loads(library.read_text(encoding="utf-8"))):
                    print("Packaged editor opened the test document and updated the isolated library")
                    break
                time.sleep(.25)
            else: raise TimeoutError("editor failed to register the opened document")
        finally:
            process.terminate()
            process.wait(timeout=10)
