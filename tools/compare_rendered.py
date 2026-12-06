"""Compare every rendered page of two same-layout PDFs. Inputs stay local."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from PIL import Image, ImageChops


def render(pdf, directory):
    subprocess.run(["pdftoppm", "-r", "96", "-png", str(pdf), str(directory / "page")], check=True)
    return sorted(directory.glob("page-*.png"), key=lambda p: int(p.stem.split("-")[-1]))


def compare(before, after):
    with tempfile.TemporaryDirectory() as left, tempfile.TemporaryDirectory() as right:
        a, b = render(before, Path(left)), render(after, Path(right))
        differences = []
        for page, (one, two) in enumerate(zip(a, b), 1):
            with Image.open(one) as x, Image.open(two) as y:
                if x.size != y.size:
                    differences.append({"page": page, "dimensions_changed": True})
                    continue
                bands = ImageChops.difference(x.convert("RGB"), y.convert("RGB")).split()
                delta = ImageChops.lighter(bands[0], ImageChops.lighter(bands[1], bands[2]))
                if bounds := delta.getbbox():
                    differences.append({"page": page, "bounds_px": bounds,
                                        "changed_pixels": sum(delta.histogram()[1:])})
        return {"before": len(a), "after": len(b), "identical": min(len(a), len(b)) - len(differences),
                "changed": differences, "dpi": 96}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--single-edit", action="store_true", help="require one small changed line with stable pagination")
    args = parser.parse_args()
    metrics = compare(args.before, args.after)
    if args.single_edit:
        changed = metrics["changed"]
        if metrics["before"] != metrics["after"] or len(changed) != 1 or "bounds_px" not in changed[0]:
            raise SystemExit(f"unexpected pagination or changed pages: {metrics}")
        left, top, right, bottom = changed[0]["bounds_px"]
        if right - left > 380 or bottom - top > 40:
            raise SystemExit(f"visual change exceeds one line: {metrics}")
    result = json.dumps(metrics, indent=2)
    if args.output:
        args.output.write_text(result + "\n", encoding="utf-8")
    print(result)
