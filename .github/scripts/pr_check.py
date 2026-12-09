"""PR hygiene gate (AGENTS.md §5): issue link, title and commit format, size cap, large files.

Threat model: catches honest drift (a forgotten `Closes #N`, a capitalised subject, an oversized
or binary-heavy PR). It does not stop a hostile author: CI runs the base branch's copy of this
script when one exists, but labels, the body and git history are the author's to shape, and review
holds those. Stdlib only, so it runs on a bare GitHub-hosted runner.
"""

import os
import re
import subprocess
import sys

TYPES = "feat|fix|perf|refactor|test|docs|ci|chore|build|revert"
SCOPES = "store|schema|http|page|mcp|cli|blobs|wake|container|ci|harness|docs|deps"
SUBJECT = re.compile(rf"^({TYPES})(\(({SCOPES})\))?!?: [a-z].*\S$")
ISSUE_LINK = re.compile(r"(?i)\b(close[sd]?|fix(e[sd])?|resolve[sd]?|refs?)\s+#\d+\b")
SIZE_CAP = 600
LARGE_FILE = 512 * 1024
OVERSIZE_LABEL = "large-change"
UNCOUNTED = re.compile(r"^(Cargo\.lock|LICENSE-[A-Z]+|docs/.*)$")


def subject_errors(kind, subject):
    if SUBJECT.match(subject):
        return []
    return [f"{kind} `{subject}` is not `<type>(<scope>): <lowercase summary>` (AGENTS.md §5)"]


def link_errors(body):
    if ISSUE_LINK.search(body or ""):
        return []
    return ["the PR body links no issue (`Closes #N` or `Refs #N`)"]


def counted_additions(numstat):
    """Sum added lines from `git diff --numstat`, skipping binaries and uncounted paths."""
    total = 0
    for line in numstat.splitlines():
        added, _, path = line.split("\t", 2)
        if added == "-" or UNCOUNTED.match(path):
            continue
        total += int(added)
    return total


def size_errors(added, labels):
    if added <= SIZE_CAP or OVERSIZE_LABEL in labels:
        return []
    return [f"{added} added lines over the {SIZE_CAP} cap: split, or label `{OVERSIZE_LABEL}` with a reason in the body"]


def large_file_errors(sizes):
    return [f"`{p}` is {s // 1024} KiB; nothing over {LARGE_FILE // 1024} KiB goes in git"
            for p, s in sizes.items() if s > LARGE_FILE]


def parse_ls_tree(out):
    """`git ls-tree -z -r -l` records → {path: size}; gitlinks (submodules) have no size and are skipped."""
    sizes = {}
    for rec in filter(None, out.split("\0")):
        meta, path = rec.split("\t", 1)
        kind, size = meta.split()[1], meta.split()[3]
        if kind == "blob":
            sizes[path] = int(size)
    return sizes


def blob_sizes(base, head):
    changed = set(filter(None, git("diff", "-z", "--name-only", "--diff-filter=AM", f"{base}...{head}").split("\0")))
    return {p: s for p, s in parse_ls_tree(git("ls-tree", "-z", "-r", "-l", head)).items() if p in changed}


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def main():
    base, head = os.environ["BASE_SHA"], os.environ["HEAD_SHA"]
    labels = {l for l in os.environ.get("PR_LABELS", "").split(",") if l}
    errors = subject_errors("title", os.environ["PR_TITLE"]) + link_errors(os.environ.get("PR_BODY"))
    for subject in git("log", "--no-merges", "--format=%s", f"{base}..{head}").splitlines():
        errors += subject_errors("commit", subject)
    errors += size_errors(counted_additions(git("-c", "core.quotePath=false", "diff", "--numstat", "--no-renames", f"{base}...{head}")), labels)
    errors += large_file_errors(blob_sizes(base, head))
    for e in errors:
        print(f"::error::{e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
