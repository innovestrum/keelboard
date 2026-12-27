"""Makes the draft of a release, for the workflow `release` (ADR-0023).

    release.py check <number>             before anything is built: is this a release that can be made?
    release.py draft <number> <folder>    leaves the six files of the folder and the text as a draft

A draft is seen by people with write access only, and makes no tag. Publishing it is a person's step.

Threat model. Must catch: what somebody forgets or mixes up. A number that isn't everywhere, or was used before, a commit
that isn't tested, a file that is missing, damaged or of another number, a second draft beside the first. It doesn't stop
somebody with write access to the repository: they can make a release without it.
Stdlib and gh only, as they are on GitHub's runners.
"""

import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

import what_changed

ROOT = Path(__file__).parents[2]
NUMBER = re.compile(r"(0|[1-9]\d*)(\.(0|[1-9]\d*)){2}")
SUMS = "SHA256SUMS"
TEXTS = "LICENSES.txt"
FILES = {"keelboard-Darwin-arm64", "keelboard-Darwin-x86_64", "keelboard-Linux-aarch64", "keelboard-Linux-x86_64", TEXTS, SUMS}


class Refused(Exception):
    pass


def gh(*args):
    done = subprocess.run(["gh", *args], capture_output=True, text=True)
    if done.returncode:
        raise Refused(f"gh {args[0]}: {done.stderr.strip() or done.stdout.strip()}")
    return done.stdout


def api(path):
    return json.loads(gh("api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"))


def pages(path):
    return sum(json.loads(gh("api", "--paginate", "--slurp", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}")), [])


def text_of(number):
    return ROOT / f".github/releases/{number}.md"


def check(number):
    if os.environ["GITHUB_REF"] != "refs/heads/main":
        raise Refused(f"a release is made from main, and this is {os.environ['GITHUB_REF']}")
    if not NUMBER.fullmatch(number):
        raise Refused(f"'{number}' is no number of a release, such as 0.1.0")
    cargo = re.search(r'^version = "(.*)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.MULTILINE)[1]
    plugin = json.loads((ROOT / "plugin/.claude-plugin/plugin.json").read_text(encoding="utf-8")).get("version")
    for file, found in (("Cargo.toml", cargo), ("plugin.json", plugin)):
        if found != number:
            raise Refused(f"{file} says {found}, not {number}")
    text = text_of(number)
    if not text.is_file() or not text.read_text(encoding="utf-8").strip():
        raise Refused(f"the release has no text: {text.relative_to(ROOT)}")
    # By the beginning of the name, so v0.1.0 finds v0.1.01 too.
    if any(tag["ref"] == f"refs/tags/v{number}" for tag in api(f"git/matching-refs/tags/v{number}")):
        raise Refused(f"there is a tag v{number} already, and a number is used once")
    # Drafts are in this list for a token that may write, so only for the job that makes one.
    for release in pages("releases?per_page=100"):
        if release["tag_name"] == f"v{number}":
            kind = "draft" if release["draft"] else "release"
            raise Refused(f"there is a {kind} v{number} already: {release['html_url']}")


def digests(folder):
    """{name: sha256} of exactly the six files, each as SHA256SUMS has it."""
    there = {path.name: path.read_bytes() for path in folder.iterdir()}
    if set(there) != FILES:
        raise Refused(f"these files are missing or too many: {', '.join(sorted(FILES ^ set(there)))}")
    found = {name: hashlib.sha256(body).hexdigest() for name, body in there.items()}
    lines = [line.split() for line in there[SUMS].decode().splitlines()]
    if sorted(lines) != sorted([digest, name] for name, digest in found.items() if name != SUMS):
        raise Refused(f"{SUMS} doesn't fit the files beside it")
    return found


def draft(number, folder):
    check(number)
    commit = os.environ["GITHUB_SHA"]
    if not what_changed.whole_green_run(commit, "push", api):
        raise Refused(f"`ci` has no whole green run on main for {commit}. Once it has one, re-run this job")
    found = digests(folder)
    first = (folder / TEXTS).read_text(encoding="utf-8").partition("\n")[0]
    if f"keelboard {number}," not in first:
        raise Refused(f"{TEXTS} is of another number: {first}")
    tag = f"v{number}"
    gh("release", "create", tag, *(str(folder / name) for name in sorted(FILES)), "--draft", "--target", commit,
       "--title", f"keelboard {number}", "--notes-file", str(text_of(number)))
    made = json.loads(gh("release", "view", tag, "--json", "isDraft,targetCommitish,assets,url"))
    kept = {asset["name"]: asset["digest"].removeprefix("sha256:") for asset in made["assets"]}
    if (made["isDraft"], made["targetCommitish"], kept) != (True, commit, found):
        raise Refused(f"GitHub has something else than was sent. Delete this draft: {made['url']}")
    return made["url"]


def main():
    match sys.argv[1:]:
        case ["check", number]:
            check(number)
            said = f"{number} can be made out of {os.environ['GITHUB_SHA']}."
        case ["draft", number, folder]:
            url = draft(number, Path(folder))
            said = f"The draft of {number} is there: {url}\n\nNothing is public. Publishing it is a person's step, and can't be undone (ADR-0023)."
        case _:
            sys.exit(__doc__)
    print(said)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        print(said, file=summary)


if __name__ == "__main__":
    try:
        main()
    except Refused as why:
        sys.exit(f"::error::No draft was made: {why}")
