"""Scan distribution trees, ZIP contents, embedded WASM and reachable Git blobs."""
import argparse
import base64
import io
import getpass
import socket
import tarfile
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import zipfile

MAX_MEMBER = 256 * 1024 * 1024
EXCLUDE = {".git", "target", "node_modules", "__pycache__", "dist"}
BLOCKED = {".pdb", ".map", ".dmp", ".pem", ".key"}
PATTERNS = [
    re.compile(rb"(?:gh[pousr]_[0-9a-zA-Z]{36,}|github_pat_[A-Za-z0-9_]{50,}|AKIA[0-9A-Z]{16})(?![A-Za-z0-9])"),
    re.compile(b"-----BEGIN " + rb"(?:[A-Z]+ )?PRIVATE KEY-----"),
    re.compile(rb"(?:[a-zA-Z]:[/\\]Users[/\\]|/(?:Users|home)/)[A-Za-z0-9_.-]+[/\\](?:Documents|Downloads|Desktop|AppData|\.cargo|\.rustup|\.codex)[/\\]",re.I),
]


def inspect(name, data, markers, nesting=0):
    errors = set()
    path = PurePosixPath(name.replace("\\", "/"))
    suffix = path.suffix.lower()
    if suffix in BLOCKED or path.name in {".env", "library.json", "credentials.json"}:
        errors.add("private configuration or development artifact")
    lower = data.lower()
    if any(m in lower for m in markers):
        errors.add("local build path")
    for block in (data, data.replace(b"\0", b"") if b"\0" in data[:4096] else data):
        if any(pattern.search(block) for pattern in PATTERNS):
            errors.add("credential or private path signature")
    if suffix == ".exe" and not data.startswith(b"MZ"):
        errors.add("invalid executable header")
    if suffix == ".wasm" and not data.startswith(b"\x00asm"):
        errors.add("invalid WASM header")
    if path.name.lower() == "glyph.html":
        guide = re.search(rb'<script type="application/json" id="import-tab-guides">(.*?)</script>', data, re.S)
        module = re.search(rb'const GLYPH_ENGINE = "([A-Za-z0-9+/=]+)"', data)
        if guide is None or json.loads(guide[1]) != []:
            errors.add("missing or populated local tab guide")
        if module is None:
            errors.add("missing embedded WASM")
        else:
            errors.update(inspect("embedded.wasm", base64.b64decode(module[1], validate=True), markers, nesting+1))
    if data.startswith(b"PK\x03\x04"):
        if nesting >= 4:
            return errors | {"excessive archive nesting"}
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            if sum(p.file_size for p in archive.infolist()) > MAX_MEMBER * 3:
                return errors | {"archive too large to inspect"}
            for member in archive.infolist():
                if member.is_dir():
                    continue
                inner = PurePosixPath(member.filename.replace("\\","/"))
                if inner.is_absolute() or ".." in inner.parts or member.file_size > MAX_MEMBER:
                    errors.add("unsafe archive member")
                    continue
                errors.update(f"{inner}: {e}" for e in inspect(str(inner),archive.read(member),markers,nesting+1))
    if suffix == ".crate" and data.startswith(b"\x1f\x8b"):
        if nesting >= 4:
            return errors | {"excessive archive nesting"}
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
            total = 0
            for member in tar:
                if not member.isfile():
                    continue
                total += member.size
                if member.size > MAX_MEMBER or total > MAX_MEMBER * 3:
                    return errors | {"source archive too large to inspect"}
                with tar.extractfile(member) as stream:
                    errors.update(f"{member.name}: {e}" for e in inspect(member.name,stream.read(),markers,nesting+1))
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="*", type=Path)
    parser.add_argument("--prefix", action="append", default=[])
    parser.add_argument("--history", type=Path)
    parser.add_argument("--private-labels", type=Path, help="local-only text file with one private identifier per line")
    args = parser.parse_args()
    if not args.files and not args.history:
        parser.error("select files, directories or --history")
    prefixes = [str(Path.home()), *args.prefix]
    if os.environ.get("CARGO_HOME"):
        prefixes.append(str(Path(os.environ["CARGO_HOME"]).resolve()))
    markers = {p.replace("\\",s).replace("/",s).lower().encode(enc) for p in prefixes if p
               for s in ("/","\\") for enc in ("utf-8","utf-16-le")}
    labels = set()
    if not os.environ.get("CI"):
        labels.update(x for x in (getpass.getuser(),socket.gethostname()) if len(x)>4 and x.lower() not in {"admin","administrator","runner","builder","ubuntu"})
    if args.private_labels:
        labels.update(x.strip() for x in args.private_labels.read_text(encoding="utf-8-sig").splitlines() if x.strip())
    markers.update(x.lower().encode(enc) for x in labels for enc in ("utf-8","utf-16-le"))
    count = 0
    failures = 0
    def check(name, data):
        nonlocal count, failures
        count += 1
        try:
            errors = inspect(name,data,markers)
        except (OSError, ValueError, zipfile.BadZipFile, tarfile.TarError):
            errors = {"unreadable distribution member"}
        if errors:
            failures += 1
            print(name, " | ".join(sorted(errors)))
    for root in args.files:
        paths = sorted(root.rglob("*")) if root.is_dir() else [root]
        for p in paths:
            if p.is_file() and not any(part in EXCLUDE for part in p.relative_to(root).parts):
                check(p.name, p.read_bytes())
    if args.history:
        command = ["git","-C",str(args.history)]
        objects = subprocess.check_output([*command,"rev-list","--objects","--all"]).decode().splitlines()
        if not objects:
            raise SystemExit("repository contains no reachable commits")
        for entry in objects:
            oid,_,name = entry.partition(" ")
            kind = subprocess.check_output([*command,"cat-file","-t",oid]).strip()
            if kind in {b"blob", b"commit", b"tag"}:
                check(name or kind.decode(),subprocess.check_output([*command,"cat-file",kind.decode(),oid]))
    print(f"Scanned {count} files or Git objects, {failures} failures.")
    return bool(failures)

if __name__ == "__main__":
    sys.exit(main())
