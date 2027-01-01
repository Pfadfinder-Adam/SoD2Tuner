"""notices.py <folder of Cargo.toml> <output file> - license texts of all libraries in the Windows program."""
import json
import pathlib
import subprocess
import sys

NAMES = ("license", "licence", "copying", "notice", "unlicense", "ofl", "ufl", "copyright")


def texts(folder):
    files = sorted(p for p in folder.rglob("*") if p.is_file() and p.suffix.lower() in ("", ".txt", ".md", ".apache", ".mit"))
    return [p for p in files if any(n in p.name.lower() for n in NAMES)]


def main(project, output):
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"]
    data = json.loads(subprocess.run(command, cwd=project, check=True, capture_output=True).stdout)
    used = {n["id"] for n in data["resolve"]["nodes"]}
    libraries = [p for p in data["packages"] if p["id"] in used and p["source"]]
    same = {}  # text -> names of the files that hold it
    lines = ["Libraries in SoD2 Tuner and their licenses. The license texts follow the list.",
             "A library that brings no text of its own is under the standard text of its license, which stands below too.", ""]
    for p in sorted(libraries, key=lambda p: (p["name"], p["version"])):
        name = f"{p['name']} {p['version']}"
        if not p["license"] and not p["license_file"]:
            sys.exit(f"{name} names no license")
        lines.append(f"{name} - {p['license'] or p['license_file']} - {p['repository'] or 'crates.io'}")
        for f in texts(pathlib.Path(p["manifest_path"]).parent):
            text = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            same.setdefault(text, []).append(f"{name}: {f.name}")
    for text, files in same.items():
        lines += ["", "=" * 100, *files, "=" * 100, "", text]
    pathlib.Path(output).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(libraries)} libraries, {len(same)} different texts")


if __name__ == "__main__":
    main(*sys.argv[1:])
