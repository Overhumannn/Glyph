"""Package clean CI builds. Each invocation writes to a separate candidate directory."""
import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
ICON = ROOT / "crates/app/assets"
MARK = ROOT / "assets/branding/glyph-mark.png"


def run(*command, **kwargs):
    subprocess.run([str(x) for x in command], check=True, **kwargs)


def legal(destination, inventory):
    destination.mkdir(parents=True, exist_ok=True)
    for name in ["LICENSE", "NOTICE", "THIRD-PARTY.md"]:
        shutil.copyfile(ROOT / name, destination / name)
    for name in ["SBOM.cdx.json", "THIRD-PARTY-NOTICES.txt"]:
        shutil.copyfile(inventory / name, destination / name)
    if (inventory / "MPL-SOURCES.zip").is_file():
        shutil.copyfile(inventory / "MPL-SOURCES.zip", destination / "MPL-SOURCES.zip")


def archive(directory, output):
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED, compresslevel=7) as file:
        for path in sorted(directory.rglob("*")):
            if path.is_file():
                member = zipfile.ZipInfo(path.relative_to(directory).as_posix(), (2000,1,1,0,0,0))
                member.compress_type = zipfile.ZIP_DEFLATED
                file.writestr(member, path.read_bytes())


def windows(stage, out, binary, inventory):
    payload = stage / "Glyph"
    legal(payload, inventory)
    for src, dest in [("glyph.exe","Glyph.exe"), ("glyph-home.exe","GlyphHome.exe")]:
        shutil.copyfile(binary / src, payload / dest)
    archive(payload, out / f"Glyph-{VERSION}-windows-x64.zip")
    installer = out / f"Glyph-{VERSION}-windows-x64-setup.exe"
    script = stage / "installer.nsi"
    # NSIS removes only files installed by this package.
    include = "\n".join(f'File "{p}"' for p in sorted(payload.iterdir()))
    remove = "\n".join(f'Delete "$INSTDIR\\{p.name}"' for p in sorted(payload.iterdir()))
    script.write_text((ROOT/"tools/installer.nsi.in").read_text().replace("@FILES@",include)
                      .replace("@DELETE@",remove).replace("@OUT@",str(installer)).replace("@ICON@",str(ICON/"glyph.ico"))
                      .replace("@VERSION@",VERSION),
                      encoding="utf-8-sig")
    run(os.environ.get("MAKENSIS","makensis"), "-V2" if os.name!="nt" else "/V2", script)


def linux(stage, out, binary, inventory):
    app = stage / "AppDir"
    usr = app/"usr"
    legal(usr/"share/doc/glyph", inventory)
    (usr/"bin").mkdir(parents=True)
    shutil.copy2(binary/"glyph", usr/"bin/glyph")
    icon = usr/"share/icons/hicolor/256x256/apps/glyph.png"
    icon.parent.mkdir(parents=True)
    run("convert",MARK,"-resize","256x256",icon)
    desktop = usr/"share/applications/glyph.desktop"
    desktop.parent.mkdir(parents=True)
    desktop.write_text("[Desktop Entry]\nType=Application\nName=Glyph\nExec=glyph %f\nIcon=glyph\nCategories=Office;WordProcessor;\n")
    deb = stage/"deb"
    shutil.copytree(usr,deb/"usr")
    (deb/"DEBIAN").mkdir()
    (stage/"debian").mkdir()
    (stage/"debian/control").write_text("Source: glyph\nSection: editors\nPriority: optional\nMaintainer: Glyph Contributors <maintainers@example.invalid>\n\nPackage: glyph\nArchitecture: any\nDescription: Local document editor\n")
    shlibs = subprocess.check_output(["dpkg-shlibdeps","-O","-e"+str(usr/"bin/glyph")],cwd=stage,text=True).strip()
    dependencies = next(line.split("=",1)[1] for line in shlibs.splitlines() if line.startswith("shlibs:Depends="))
    (deb/"DEBIAN/control").write_text(f"Package: glyph\nVersion: {VERSION}\nArchitecture: amd64\nMaintainer: Glyph Contributors <maintainers@example.invalid>\nDepends: {dependencies}\nDescription: Offline Rust document editor\n")
    run("dpkg-deb","--root-owner-group","--build",deb,out/f"Glyph-{VERSION}-linux-amd64.deb")
    appimage = out/f"Glyph-{VERSION}-linux-x86_64.AppImage"
    run(os.environ["LINUXDEPLOY"],"--appdir",app,"-e",usr/"bin/glyph","-d",desktop,"-i",icon,"--output","appimage",
        env={**os.environ,"APPIMAGE_EXTRACT_AND_RUN":"1","OUTPUT":str(appimage),"ARCH":"x86_64"},cwd=stage)
    if not appimage.is_file():
        raise RuntimeError("AppImage builder did not produce the requested artifact")


def macos(stage, out, binary, inventory):
    app = stage/"Glyph.app"
    contents = app/"Contents"
    resources = contents/"Resources"
    legal(resources/"Licenses",inventory)
    executables = contents/"MacOS"
    executables.mkdir()
    shutil.copy2(binary/"glyph",executables/"Glyph")
    icons = stage/"Glyph.iconset"
    icons.mkdir()
    for size in [16,32,128,256,512]:
        for scale in (1,2):
            pixels = str(size*scale)
            run("sips","-z",pixels,pixels,MARK,"--out",icons/f"icon_{size}x{size}{'@2x' if scale==2 else ''}.png",
                stdout=subprocess.DEVNULL)
    run("iconutil","--convert","icns",icons,"--output",resources/"Glyph.icns")
    with (contents/"Info.plist").open("wb") as file:
        plistlib.dump({"CFBundleExecutable":"Glyph","CFBundleIdentifier":"org.glyph.editor","CFBundleName":"Glyph",
            "CFBundleVersion":VERSION,"CFBundleShortVersionString":VERSION,"CFBundleIconFile":"Glyph.icns",
            "CFBundlePackageType":"APPL","NSHighResolutionCapable":True},file)
    identity = os.environ.get("GLYPH_MAC_APP_IDENTITY")
    run("codesign","--force","--sign",identity or "-",*(["--timestamp","--options","runtime"] if identity else []),app)
    run("codesign","--verify","--deep","--strict",app)
    run("ditto","-c","-k","--keepParent",app,out/f"Glyph-{VERSION}-macOS.app.zip")
    pkg = out/f"Glyph-{VERSION}-macOS.pkg"
    signature = os.environ.get("GLYPH_MAC_INSTALLER_IDENTITY")
    run("pkgbuild","--component",app,"--install-location","/Applications","--version",VERSION,
        "--identifier","org.glyph.editor",*(["--sign",signature] if signature else []),pkg)
    if profile := os.environ.get("GLYPH_NOTARY_PROFILE"):
        run("xcrun","notarytool","submit",pkg,"--keychain-profile",profile,"--wait")
        run("xcrun","stapler","staple",pkg)


def checksums(out):
    files = sorted(p for p in out.iterdir() if p.is_file() and p.name != "SHA256SUMS.txt")
    lines = []
    for path in files:
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream,"sha256").hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    (out/"SHA256SUMS.txt").write_bytes("".join(lines).encode())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["windows","linux","macos","web","source"])
    parser.add_argument("output",type=Path)
    parser.add_argument("--binary",type=Path)
    parser.add_argument("--inventory",type=Path)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True,exist_ok=True)
    if any(out.iterdir()):
        parser.error("choose an empty output directory")
    if args.platform != "source" and (not args.binary or not args.inventory):
        parser.error("binary and inventory paths are required")
    with tempfile.TemporaryDirectory(prefix="glyph-pack-") as temp:
        stage = Path(temp)
        if args.platform == "source":
            run("git","archive","--format=zip",f"--prefix=Glyph-{VERSION}/",f"--output={out/f'Glyph-{VERSION}-source.zip'}","HEAD",cwd=ROOT)
            if args.inventory:
                shutil.copyfile(args.inventory/"SBOM.cdx.json",out/"SBOM.cdx.json")
        elif args.platform == "web":
            legal(stage,args.inventory)
            shutil.copyfile(args.binary/"Glyph.html",stage/"Glyph.html")
            archive(stage,out/f"Glyph-{VERSION}-web.zip")
        else:
            {"windows":windows,"linux":linux,"macos":macos}[args.platform](stage,out,args.binary.resolve(),args.inventory.resolve())
    checksums(out)
