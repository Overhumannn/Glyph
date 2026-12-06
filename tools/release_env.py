"""Run a release build with stable source names in distributed objects."""
import argparse
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def environment(target):
    env = os.environ.copy()
    home = Path.home()
    cargo = Path(env.get("CARGO_HOME", home / ".cargo")).resolve()
    output = Path(env.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    flags = []
    for directory, alias in [(home, "builder"), (sysroot, "rust"), (cargo, "cargo"),
                             (ROOT, "glyph"), (output, "build")]:
        for path in dict.fromkeys([str(directory), directory.as_posix()]):
            flags.append(f"--remap-path-prefix={path}={alias}")
    if target.endswith("windows-msvc"):
        flags += ["-Clink-arg=/Brepro", "-Clink-arg=/PDBALTPATH:%_PDB%"]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    env["CARGO_INCREMENTAL"] = "0"
    env["SOURCE_DATE_EPOCH"] = env.get("SOURCE_DATE_EPOCH", "946684800")
    return env


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target")
    parser.add_argument("arguments", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    subprocess.run(["cargo", "build", "--locked", "--release", "--target", args.target,
                    *args.arguments], cwd=ROOT, env=environment(args.target), check=True)
