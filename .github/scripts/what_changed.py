"""Has anything but documents changed since all of `ci` was green? The first job of ci.yml asks (docs/develop.md).

It writes `code=false` only when it finds a commit that was tested whole and differs from what would be merged now
in documents alone. Such a commit is
- one of the PR's own that holds today's tip of the base, so what was tested then was that commit and nothing else; or
- the tip of the base itself, for a PR of documents alone.
Tested whole: GitHub has a green run of ci.yml for it in which no job was skipped.

`what_changed.py hide` deletes the documents in the checkout. The jobs that a push of documents skips start with it, so a
test that reads one is red at once, not skipped in silence later.

Threat model. Must catch: code pushed first and documents after, whether the run for the code is red, cancelled, unfinished
or was itself skipped; a rebase, a force-push, a base that moved; a commit that weakens ci.yml or this script and is taken
back; a PR that was aimed at another branch before; an API that is down. Any doubt, an error in here included, is a whole
run. Lets through: a PR whose own ci.yml tests less, as before (review holds it, and `main` runs everything); what changes
without a commit, such as a new Rust, until the push to `main`; a `main` whose history was rewritten.
Stdlib, git and gh only, as they are on GitHub's runners.
"""

import json
import os
import re
import subprocess
import sys

DOCUMENT = re.compile(r"(README|AGENTS|SECURITY)\.md|(docs|\.claude)/(.*/)?[^/]+\.md|assets/.+")
# The step in ci.yml that runs this. It is skipped where the base isn't `main`, and such a run proves nothing here.
STEP = "Look for a whole green run"


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True, timeout=60).stdout


def git(*args):
    return run("git", *args)


def api(path):
    return json.loads(run("gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"))


def is_document(path):
    return DOCUMENT.fullmatch(path) is not None


def only_documents(old, new):
    # Without renames: code that moves to docs/ counts as code that is gone.
    return all(map(is_document, git("diff", "-z", "--no-renames", "--name-only", old, new).split("\0")[:-1]))


def candidates(merge, head):
    """The commits that would prove enough if they were tested whole, newest first, each with the event of its run."""
    base, merged = git("rev-parse", f"{merge}^1", f"{merge}^2").split()
    if merged != head:
        raise ValueError(f"{merge} doesn't merge {head}")
    own = git("rev-list", "--ancestry-path", f"{base}..{head}").split()
    found = [(commit, "pull_request") for commit in own] + [(base, "push")]
    return [(commit, event) for commit, event in found if only_documents(commit, merge)]


def is_whole(listed, event):
    jobs = listed["jobs"]
    if not jobs or len(jobs) != listed["total_count"] or any(job["conclusion"] != "success" for job in jobs):
        return False
    steps = [step["conclusion"] for job in jobs for step in job["steps"] if step["name"] == STEP]
    return event == "push" or steps == ["success"]


def whole_green_run(commit, event, ask):
    runs = ask(f"actions/workflows/ci.yml/runs?head_sha={commit}&event={event}&status=success")["workflow_runs"]
    for found in runs:
        if found["head_sha"] == commit and is_whole(ask(f"actions/runs/{found['id']}/jobs?per_page=100"), event):
            return found["html_url"]
    return None


def look(merge, head, ask=api):
    """(whether to run everything, why)"""
    try:
        for commit, event in candidates(merge, head):
            if url := whole_green_run(commit, event, ask):
                return False, f"Only documents differ from {commit[:7]}, which was green in a whole run: {url}"
    except Exception as cause:  # whatever it is, the answer to it is a whole run
        return True, f"Everything runs: {type(cause).__name__}: {cause}"
    return True, "Everything runs: no whole green run of the same code."


def hide():
    for path in filter(is_document, git("ls-files", "-z").split("\0")):
        os.remove(path)


def main():
    if sys.argv[1:] == ["hide"]:
        return hide()
    code, why = look(os.environ["GITHUB_SHA"], os.environ["HEAD_SHA"])
    print(why)
    for name, line in [("GITHUB_STEP_SUMMARY", why), ("GITHUB_OUTPUT", f"code={str(code).lower()}")]:
        with open(os.environ[name], "a", encoding="utf-8") as file:
            print(line, file=file)


if __name__ == "__main__":
    main()
