"""Writes LICENSES.txt, the licence texts of all that is in the ready-made programs (ADR-0023).

    RUSTUP_TOOLCHAIN=<the Rust version of the Dockerfile> python3 licences.py <file to write>

It needs that toolchain with the component `rust-src`. All texts that a crate brings go in, so nobody chooses for
the reader between "MIT OR Apache-2.0".

Threat model: catches a crate that has no licence text of its own, or none that fits the licence in its Cargo.toml. It
believes what a crate says about itself: code that a crate copied from elsewhere without saying so isn't found.
Standard library only.
"""

import html
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).parents[2]
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]
# Texts that a crate leaves out, by its repository; README.md there says where each is from.
STORED = ROOT / ".github/licences"
NAME = re.compile(r"(licen[cs]e|copying|copyright|notice|unlicen[cs]e)", re.IGNORECASE)
CODE = {".rs", ".c", ".h", ".py", ".toml", ".yml", ".yaml", ".json"}
# Words that only this licence has, by its SPDX name. One that isn't here counts as missing.
MARKS = {
    "0BSD": "Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted. THE",
    "Apache-2.0": "Apache License Version 2.0, January 2004",
    "BSD-2-Clause": "Redistributions in binary form must reproduce the above copyright notice",
    "BSD-3-Clause": "endorse or promote products derived from this software without specific prior written permission",
    "ISC": "provided that the above copyright notice and this permission notice appear in all copies",
    "LLVM-exception": "LLVM Exceptions to the Apache 2.0 License",
    "MIT": "The above copyright notice and this permission notice shall be included in all copies",
    "MIT-0": "Permission is hereby granted, free of charge, to any person obtaining a copy",
    "Unicode-3.0": "UNICODE LICENSE V3",
    "Unlicense": "This is free and unencumbered software released into the public domain",
    "Zlib": "This software is provided 'as-is', without any express or implied warranty",
}


def stop(why):
    raise SystemExit(f"licences: {why}")


def plain(text):
    """Without its line breaks and quotation marks, which differ from copy to copy."""
    return " ".join(re.sub("[‘’`\"]", "'", text).split())


def cargo(folder, *args):
    # The bootstrap variable: the standard library's own Cargo.toml has parts that a stable cargo refuses.
    done = subprocess.run(["cargo", *args], cwd=folder, env={**os.environ, "RUSTC_BOOTSTRAP": "1"},
                          stdout=subprocess.PIPE, text=True)
    return done.stdout if done.returncode == 0 else stop(f"cargo {args[0]} failed in {folder}")


def crates(folder, *options):
    """The packages below the one in `folder` whose code is in a program for one of the targets."""
    found = set()
    for target in TARGETS:
        tree = ["tree", "--locked", "--prefix", "none", "--format", "{p}", "--target", target, *options, "--edges"]
        inside = cargo(folder, *tree, "normal,no-proc-macro").splitlines()
        # What a macro crate writes ends up in the program; the crates it is made with don't.
        inside += [line for line in cargo(folder, *tree, "normal").splitlines() if "(proc-macro)" in line]
        found |= {tuple(line.split()[:2]) for line in inside if line}
    # All features: without them it leaves out the crates of a feature that isn't on by itself.
    known = json.loads(cargo(folder, "metadata", "--locked", "--all-features", "--format-version", "1"))["packages"]
    packages = {(p["name"], f"v{p['version']}"): p for p in known}
    if found - packages.keys():
        stop(f"cargo metadata doesn't know what cargo tree found: {sorted(found - packages.keys())}")
    return [packages[key] for key in sorted(found)]


def read(path):
    """Old notices aren't always UTF-8, and it is the names of their authors that would be lost."""
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        text = path.read_text(encoding="latin-1")
    return stop(f"{path} isn't plain text") if "\0" in text else text


def texts(folder, leave_out="none"):
    """The licence files of `folder` itself or its LICENSES, and those further down, which may be about a part only."""
    own, deeper = [], []
    for path in sorted(folder.rglob("*")):
        names = path.relative_to(folder).parts
        if names[0].startswith(".") or names[0] == leave_out or path.suffix in CODE or not path.is_file():
            continue
        if len(names) == 1 and NAME.match(names[0]) or names[0] == "LICENSES":
            own.append(read(path))
        elif NAME.match(names[-1]) or "LICENSES" in names:
            deeper.append(read(path))
    return own, deeper


def fits(licence, found):
    """Whether the texts cover this SPDX expression: one side of an OR, both sides of an AND."""
    found = [plain(text) for text in found]
    words = {"OR": "or", "/": "or", "AND": "and", "WITH": "and", "(": "(", ")": ")"}
    names = re.findall(r"[()/]|[^\s()/]+", licence or "none")
    # Nothing but these words, True and False gets to eval.
    return eval(" ".join(words.get(name) or str(any(name in MARKS and MARKS[name] in text for text in found))
                         for name in names))


def of_crates(packages, stored=STORED):
    """`(name, licence, texts)` of each package. Stops at the end if one has no text, and names all of those."""
    parts, missing = [], []
    for package in packages:
        name, licence, source = f"{package['name']} {package['version']}", package["license"], package["repository"] or package["name"]
        folder = Path(package["manifest_path"]).parent
        found, deeper = texts(folder)
        # A crate can name a file in place of an expression.
        named = not licence and package["license_file"]
        if package["license_file"]:
            found.append(read(folder / package["license_file"]))
        copy = stored / ("-".join(source.removesuffix(".git").rstrip("/").split("/")[-2:]) + ".txt")
        if not named and not fits(licence, found) and copy.is_file():
            found.append(read(copy))
            named = not licence
        if not named and not fits(licence, found):
            missing.append(f"\n  {name}, licence {licence}, {source}: {copy.name}")
        parts.append((name, licence or "in its text", found + deeper))
    if missing:
        stop("no licence text that fits, neither in the crate nor in .github/licences. Copy the one of its repository "
             "there, under the name at the end of the line, and say in README.md where it is from:" + "".join(missing))
    return parts


def sqlite(packages):
    """SQLite's words stand at the top of its source, which libsqlite3-sys brings."""
    folder = next(Path(p["manifest_path"]).parent for p in packages if p["name"] == "libsqlite3-sys")
    source = (folder / "sqlite3/sqlite3.c").read_text(encoding="utf-8")
    version = re.search(r'^#define SQLITE_VERSION +"([\d.]+)"', source, re.MULTILINE)
    words = re.search(r"^\*\* The author disclaims copyright.*?never taking more than you give\.$", source, re.MULTILINE | re.DOTALL)
    if not (version and words):
        stop("SQLite's words on its copyright aren't where they were in sqlite3.c")
    return f"SQLite {version[1]}", "public domain", [re.sub(r"^\*\* ?", "", words[0], flags=re.MULTILINE)]


def rust(sysroot, version):
    """The standard library, then the crates in it. Rust's own page, COPYRIGHT-library.html, lacks some of these
    (four in 1.100.1), so only its part about Rust's own files is taken."""
    docs, source = sysroot / "share/doc/rust", sysroot / "lib/rustlib/src/rust"
    page = (docs / "COPYRIGHT-library.html").read_text(encoding="utf-8")
    own = re.search(r'<h2 id="in-tree-files">.*(?=<h2 id="out-of-tree-dependencies">)', page, re.DOTALL)
    if not own:
        stop("the page of the Rust standard library is built in another way now")
    own_files, deeper = texts(source / "library", leave_out="vendor")
    lines = html.unescape(re.sub(r"<[^>]+>", "", own[0])).splitlines()
    found = ["\n".join(line.strip() for line in lines if line.strip()),
             (STORED / "rust-lang-rust.txt").read_text(encoding="utf-8"),
             (docs / "licenses/Unicode-3.0.txt").read_text(encoding="utf-8"),
             *own_files, *deeper]
    if not fits("MIT AND Unicode-3.0 AND Apache-2.0 WITH LLVM-exception", found):
        stop("the standard library's own licence files aren't where they were in rust-src")
    inside = crates(source / "library", "--package", "std", "--features", "backtrace,panic-unwind")
    unwind = (source / "src/llvm-project/libunwind/LICENSE.TXT").read_text(encoding="utf-8")
    return ([(f"Rust standard library {version}", "MIT OR Apache-2.0, and others", found)],
            of_crates(p for p in inside if p["source"]),
            ("LLVM libunwind", "Apache-2.0 WITH LLVM-exception", [unwind]))


def write(version, sections):
    """An index, then each different text once."""
    numbers, bodies, index = {}, [], []
    for title, parts in sections:
        index += ["", title, ""]
        for name, licence, found in parts:
            for text in found:
                if plain(text) not in numbers:
                    numbers[plain(text)] = len(numbers) + 1
                    bodies.append(text.strip("\n").rstrip())
            its = sorted({numbers[plain(text)] for text in found})
            index.append(f"  {name:<34} {licence:<36} {', '.join(map(str, its))}")
    head = [f"What is in the ready-made programs of keelboard {version}, and the licences of it.", "",
            "The numbers are those of the texts below. OR in a licence is a choice: the texts of all",
            "its sides are here if the crate brings them."]
    marked = [f"\n{'=' * 88}\n[{number}]\n\n{body}" for number, body in enumerate(bodies, 1)]
    return "\n".join([*head, *index, *marked]) + "\n"


def main(target):
    def rustc(*args):
        return subprocess.run(["rustc", *args], check=True, stdout=subprocess.PIPE, text=True).stdout

    packages = crates(ROOT)
    own = next(p for p in packages if p["source"] is None)
    packages.remove(own)
    itself = [(ROOT / name).read_text(encoding="utf-8") for name in ("LICENSE-MIT", "LICENSE-APACHE")]
    inside = of_crates(packages)
    library, its_crates, unwind = rust(Path(rustc("--print", "sysroot").strip()), rustc("--version").split()[1])
    musl = ("musl", "MIT, and others", [(STORED / "musl.txt").read_text(encoding="utf-8")])
    text = write(own["version"], [
        ("keelboard", [("keelboard " + own["version"], own["license"], itself)]),
        ("Crates", inside),
        ("Brought by libsqlite3-sys", [sqlite(packages)]),
        ("From Rust", library),
        ("Crates in the Rust standard library", its_crates),
        ("Only in the programs for Linux", [musl, unwind]),
    ])
    Path(target).write_text(text, encoding="utf-8")
    print(f"{len(inside)} crates, and {len(its_crates)} in the Rust standard library - {len(text.encode())} bytes")


if __name__ == "__main__":
    main(sys.argv[1])
