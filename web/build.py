"""Build the offline, single-file browser application from the shared Rust codecs."""
import argparse
import base64
import os
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument("--wasm",type=Path,help="package this already-built release module")
    args = parser.parse_args()
    web = Path(__file__).resolve().parent
    root = web.parent
    target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target")).resolve()
    if args.wasm is None:
        import sys
        subprocess.run([sys.executable, str(root / "tools/release_env.py"), "wasm32-wasip1",
                        "-p", "glyph-web", "--target-dir", str(target)], cwd=root, check=True)
    wasm = (args.wasm or (target / "wasm32-wasip1/release/glyph_web.wasm")).read_bytes()
    if not wasm.startswith(b"\0asm"):
        parser.error("invalid WASM module")
    html = (web / "index.html").read_text(encoding="utf-8")
    for mark in ("glyph-mark.png", "glyph-mark-dark.png"):
        asset = "assets/branding/" + mark
        logo = base64.b64encode((root / asset).read_bytes()).decode("ascii")
        html = html.replace("../" + asset, "data:image/png;base64," + logo)
    css = (web / "styles.css").read_text(encoding="utf-8")
    html = html.replace('<link rel="stylesheet" href="styles.css">', "<style>" + css + "</style>")
    engine = 'const GLYPH_ENGINE = "' + base64.b64encode(wasm).decode("ascii") + '";'
    html = html.replace('<script src="engine.js"></script>', "<script>" + engine + "</script>")
    for script in ("codec.js", "model.js", "preview.js", "library.js", "tabs.js", "recovery.js", "word_layout.js", "app.js"):
        code = (web / script).read_text(encoding="utf-8")
        html = html.replace(f'<script src="{script}"></script>', "<script>" + code + "</script>")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    temporary = args.output.with_suffix(".tmp")
    temporary.write_text(html, encoding="utf-8")
    temporary.replace(args.output)
    print(args.output.resolve())


if __name__ == "__main__":
    main()
