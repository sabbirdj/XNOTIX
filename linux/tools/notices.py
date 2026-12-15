"""Writes THIRD-PARTY-NOTICES.md: everything that's inside the finished program, and the licenses of all that.

    python tools/notices.py

Run it again whenever Cargo.lock has changed. It only reads what cargo has downloaded for building.
"""

import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-unknown-linux-musl"
# Where a project lets others choose, this takes the first one that fits.
LIKED = ["MIT", "Apache-2.0", "BSD-3-Clause", "ISC", "Zlib"]

INTRO = """# Third-party notices

XNOTIX for Linux is made with the open source software below, and all of it is inside the finished program. Thank you to everyone who made it.

This file is written by `tools/notices.py`.

## More than libraries

| What | Copyright | License |
|---|---|---|
| [Selawik](https://github.com/microsoft/Selawik), the font, in this repository as `assets/fonts`, unchanged | Copyright 2015, Microsoft Corporation, with Reserved Font Name Selawik. Selawik is a trademark of Microsoft Corporation. | SIL Open Font License 1.1 |
| [The Rust standard library](https://github.com/rust-lang/rust) | The Rust Project contributors | MIT |
| [musl](https://musl.libc.org), the C library | Copyright © 2005-2020 Rich Felker, et al. | MIT |
| [libunwind of LLVM](https://github.com/llvm/llvm-project) | The LLVM Project contributors | Apache 2.0 with LLVM exceptions |

## Libraries
"""


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout


def choose(expression):
    """The license that applies here, such as MIT for "MIT OR Apache-2.0"."""
    if " AND " in expression:
        return expression
    parts = [part.strip(" ()") for part in re.split(r" OR |/", expression)]
    return next((liked for liked in LIKED if liked in parts), parts[0])


def texts_of(folder, license):
    """The files with the license. Where there are several to choose from, only the chosen one."""
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and re.match(r"(un)?licen[sc]e|copying|copyright|notice", f.name, re.I) and f.suffix.lower() not in (".rs", ".toml", ".py")]
    key = license.split("-")[0].lower()
    chosen = [f for f in files if key in f.name.lower()]
    others = [f for f in files if not re.search(r"apache|mit|bsd|zlib|unlicense|gpl|isc", f.name, re.I)]
    return [f.read_text(encoding="utf-8", errors="replace") for f in (chosen + [f for f in others if re.match("notice|copyright", f.name, re.I)] if chosen else others or files)]


def main():
    inside = set()
    for line in run("cargo", "tree", "--locked", "-e", "normal,no-proc-macro", "--target", TARGET, "--prefix", "none", "--format", "{p}").splitlines():
        name, version = line.split()[:2]
        inside.add((name, version.removeprefix("v")))
    packages = [p for p in json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"] if (p["name"], p["version"]) in inside and p["source"]]

    rows, groups = [], {}
    for package in sorted(packages, key=lambda p: (p["name"].lower(), p["version"])):
        license = choose(package["license"] or "see below")
        name = f"{package['name']} {package['version']}"
        address = package["repository"] or f"https://crates.io/crates/{package['name']}"
        rows.append(f"| [{name}]({address}) | {license} |")
        found = texts_of(Path(package["manifest_path"]).parent, license)
        if not found:
            makers = ", ".join(re.sub(r" *<[^>]*>", "", a) for a in package["authors"]) or f"The authors of {package['name']}"
            found = [f"{license}\n\nCopyright (c) {makers}"]
        for text in found:
            # The same text often has other spaces and line ends.
            text = "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip("\n\ufeff").split("\n"))
            groups.setdefault(re.sub(r"\s+", " ", text), [text, []])[1].append(name)

    lines = [INTRO, "| Library | License |\n|---|---|", *rows, "\n## The licenses"]
    font = (ROOT / "assets/fonts/LICENSE.txt").read_text(encoding="utf-8").strip()
    for text, names in [(font, ["Selawik"]), *sorted(groups.values(), key=lambda g: (-len(g[1]), g[1][0].lower()))]:
        lines.append(f"\n### {', '.join(dict.fromkeys(names))}\n\n```\n{text}\n```")
    (ROOT / "THIRD-PARTY-NOTICES.md").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} libraries, {len(groups) + 1} different texts")


main()
