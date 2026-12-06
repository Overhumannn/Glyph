"""Generate a Cargo target's CycloneDX 1.6 SBOM, notices and exact MPL source archives."""
import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import subprocess
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
MPL = {"cbindgen", "dwrote", "option-ext"}


def inventory(crate, target, output):
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    workspace = target == "workspace"
    if not workspace:
        command += ["--filter-platform", target]
    metadata = json.loads(subprocess.check_output(command, cwd=ROOT))
    packages = {p["id"]:p for p in metadata["packages"]}
    graph = {n["id"]:n["deps"] for n in metadata["resolve"]["nodes"]}
    hashes = {(p["name"],p["version"]):p["checksum"] for p in tomllib.loads((ROOT/"Cargo.lock").read_text())["package"] if "checksum" in p}
    root = next(i for i in metadata["workspace_members"] if packages[i]["name"]==crate)
    def ref(i):
        p=packages[i]
        return f"pkg:cargo/{p['name']}@{p['version']}"
    def children(i, build):
        return {edge["pkg"] for edge in graph.get(i,[]) if any(k["kind"] is None or (build and k["kind"]=="build") for k in edge["dep_kinds"])}
    def reachable(build):
        all_ids=set(); pending=[root]
        while pending:
            i=pending.pop()
            if i not in all_ids:
                all_ids.add(i);pending.extend(children(i,build))
        return all_ids
    runtime=reachable(False); ids=set(packages) if workspace else reachable(True)
    components=[]; deps=[]; body=[]; texts=defaultdict(set); covered=[]
    output.mkdir(parents=True, exist_ok=True)
    for i in sorted(ids,key=ref):
        p=packages[i]; name,version=p["name"],p["version"]; label=f"{name} {version}"
        edges = {edge["pkg"] for edge in graph.get(i, [])} if workspace else children(i,True)
        dep={"ref":ref(i),"dependsOn":sorted(map(ref,edges))}
        deps.append(dep)
        if i==root: continue
        component={"type":"library","name":name,"version":version,"bom-ref":ref(i),"purl":ref(i)}
        component["properties"]=[{"name":"glyph:dependency-scope","value":"locked workspace" if workspace else ("runtime graph" if i in runtime else "build graph")}]
        if p.get("license"):
            component["licenses"]=[{"expression":p["license"].replace("/"," OR ")}]
        if p["source"] is not None:
            checksum=hashes[(name,version)]
            component["hashes"]=[{"alg":"SHA-256","content":checksum}]
            url=f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
            component["externalReferences"]=[{"type":"distribution","url":url}]
            body.append(f"{label} | {p['license']} | {url} | SHA-256 {checksum}")
            folder=Path(p["manifest_path"]).parent
            files=[f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE","LICENCE","COPYING","COPYRIGHT","NOTICE","UNLICENSE"))]
            for child in ("assets","fonts"):
                if (folder/child).is_dir():
                    files.extend(f for f in (folder/child).rglob("*") if f.is_file() and any(t in f.name.upper() for t in ("LICENSE","COPYRIGHT","NOTICE","OFL.TXT")))
            for f in files:
                texts[f.read_text(encoding="utf-8-sig",errors="replace").strip()].add(f"{label} ({f.relative_to(folder).as_posix()})")
            if not files and p.get("authors"):
                body.append("  Upstream attribution: "+", ".join(p["authors"]))
            if name in MPL:
                archive=folder.parents[2]/"cache"/folder.parent.name/f"{name}-{version}.crate"
                source=archive.read_bytes()
                if hashlib.sha256(source).hexdigest()!=checksum: raise ValueError(f"checksum mismatch for {label}")
                covered.append((archive.name,source))
        components.append(component)
    product=packages[root]
    bom={"bomFormat":"CycloneDX","specVersion":"1.6","version":1,
         "metadata":{"component":{"type":"application","name":crate,"version":product["version"],"bom-ref":ref(root),"purl":ref(root)},
                     "properties":[{"name":"glyph:target","value":target}]},
         "components":components,"dependencies":deps}
    (output/"SBOM.cdx.json").write_text(json.dumps(bom,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    with (output/"THIRD-PARTY-NOTICES.txt").open("w",encoding="utf-8",newline="\n") as out:
        out.write(f"Glyph | {target} | Cargo dependencies\n\n")
        out.write("Unmodified MPL-2.0 covered source is available in MPL-SOURCES.zip when present, and from the exact registry URLs below under its original license.\n\n")
        out.write("\n".join(body)+"\n")
        for text,owners in sorted(texts.items(),key=lambda item:sorted(item[1])):
            out.write("\n"+"="*72+"\n"+"\n".join(sorted(owners))+"\n\n"+text+"\n")
    if covered:
        with zipfile.ZipFile(output/"MPL-SOURCES.zip","w") as bundle:
            for name,source in sorted(covered):
                bundle.writestr(zipfile.ZipInfo(name,(2000,1,1,0,0,0)),source)
    print(f"{target}: {len(components)} dependency records, {len(texts)} distinct notice texts, {len(covered)} verified MPL source archives")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("crate");parser.add_argument("target");parser.add_argument("output",type=Path)
    args=parser.parse_args();inventory(args.crate,args.target,args.output)
