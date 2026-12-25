# Modified for Grackle, 2026
"""Write packaging/THIRD-PARTY-LICENSES.txt: the licence texts of every crate compiled into
grackle, grackle-cli and grackle-indexd (plus the C FreeType that freetype-sys can build in), as their
licences require for binary distribution. Identical texts are printed once with every crate
that uses them. Run from anywhere: python3 scripts/third-party-licenses.py
"""
import hashlib, json, os, pathlib, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "packaging" / "THIRD-PARTY-LICENSES.txt"
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=root, check=True, capture_output=True, text=True).stdout


# crates linked into the shipped binaries (normal dependencies only, no build tools or tests)
linked = set()
for binary in ("grackle", "grackle-cli", "grackle-indexd"):
    for line in cargo("tree", "--locked", "-p", binary, "-e", "normal", "--prefix", "none", "-f", "{p}").splitlines():
        name, version = line.split()[:2]
        linked.add((name, version.lstrip("v")))
meta = json.loads(cargo("metadata", "--format-version", "1"))
workspace = {p["name"] for p in meta["packages"] if p["source"] is None}

texts = {}  # sha -> (text, [crate labels])
missing, crates = [], 0
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if (p["name"], p["version"]) not in linked or p["name"] in workspace:
        continue
    crates += 1
    label = f'{p["name"]} {p["version"]} ({p.get("license") or "see text"})'
    d = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in d.iterdir() if f.is_file() and f.name.upper().startswith(NAMES))
    if p["name"] == "freetype-sys" and (d / "freetype2" / "docs" / "FTL.TXT").exists():
        files.append(d / "freetype2" / "docs" / "FTL.TXT")  # the C library, built where the system has none
    if not files:
        missing.append(f'{label}, {p.get("repository") or "no repository given"}')
    for f in files:
        text = f.read_text(errors="replace").strip()
        key = hashlib.sha256(text.encode()).hexdigest()
        texts.setdefault(key, (text, []))[1].append(label if f.parent == d else f"{label}: the C FreeType library (FreeType License)")

with open(out, "w") as o:
    o.write("Third-party software compiled into Grackle\n")
    o.write("==========================================\n\n")
    o.write("Grackle itself is MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE); see ATTRIBUTION.md for the\n")
    o.write("parts that come from other projects. Below: every Rust crate (and the C FreeType) built into\n")
    o.write(f"the grackle, grackle-cli and grackle-indexd binaries, {crates} crates in all, with their licence texts.\n")
    if missing:
        o.write("\nNo licence file shipped in the crate (licence per its Cargo.toml):\n")
        o.writelines(f"  {m}\n" for m in missing)
    for text, users in sorted(texts.values(), key=lambda t: t[1][0]):
        o.write("\n" + "-" * 78 + "\n")
        o.writelines(f"{u}\n" for u in users)
        o.write("-" * 78 + "\n\n" + text + "\n")
print(f"{out.relative_to(root)}: {len(texts)} distinct texts, {len(missing)} crates without a licence file")
