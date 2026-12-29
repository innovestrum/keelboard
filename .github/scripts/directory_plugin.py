"""Makes directory-plugin/, the plugin for Claude's plugin directory, out of plugin/ (ADR-0033).

    directory_plugin.py        after each change in plugin/. test_directory_plugin.py is red without it

The two differ in how the program gets to the computer, and in nothing else but the README with its pictures. All that is
in plugin/ goes over as it is, but for what LEFT_OUT and `made` name, and PICTURES come from the main README's. What is written by hand in directory-plugin/ stays, and so does the clip that examples/show.mjs makes: the files in OWN, OWN_FIELDS
of the manifest, and the last part of the skill `settings`.
Stdlib only.
"""

import json
import re
from pathlib import Path

ROOT = Path(__file__).parents[2]
OURS = ROOT / "plugin"
THEIRS = ROOT / "directory-plugin"
# What fetches the program, and what only we need.
LEFT_OUT = {"get.sh", "program.txt", "tests/pane.test.ts"}
OWN = {"README.md", "first-start.sh", "install.txt", "assets/show.svg"}
PICTURES = ("assets/logo.svg", "assets/one-place.svg", "assets/bridge.svg")
MANIFEST = ".claude-plugin/plugin.json"
OWN_FIELDS = ("description", "homepage")
SERVER = ".mcp.json"
HOOKS = "hooks/hooks.json"
SETTINGS = "skills/settings/SKILL.md"
# From here on the skill is about getting the program.
PROGRAM = "\n## 3. Get the program\n"
BUILDS = " Bash(command -v cargo)"
# Claude Code writes these where a plugin is loaded with --plugin-dir, and a Mac the last one. None is
# ever in a commit: a test holds that.
NOT_OURS = re.compile(r"tsconfig\.json|\.claude-plugin/types/.*|(.*/)?\.DS_Store")


def files(folder):
    """All but what is only on this computer."""
    found = {str(path.relative_to(folder)) for path in folder.rglob("*") if path.is_file()}
    return {path for path in found if not NOT_OURS.fullmatch(path)}


def as_text(value):
    return (json.dumps(value, indent=2, ensure_ascii=False) + "\n").encode()


def manifest(ours, theirs):
    made = json.loads(ours)
    # Ours has the hosts here from which it fetches the program.
    made["network"] = {"hosts": ["127.0.0.1", "localhost"]}
    own = json.loads(theirs)
    return as_text(made | {name: own[name] for name in OWN_FIELDS})


def server(ours, _):
    """Without the project's folder, which Claude Code gives a server by itself. The directory wants no other variable
    than the plugin's folder there."""
    made = json.loads(ours)
    made["mcpServers"]["keelboard"].pop("env")
    return as_text(made)


def hooks(ours, _):
    """Without the line that says what came of the download."""
    made = json.loads(ours)
    for on in made["hooks"].values():
        for group in on:
            group["hooks"] = [hook for hook in group["hooks"] if "/first-start.sh" not in hook["command"]]
    return as_text(made)


def settings(ours, theirs):
    head, _, _ = parted(ours)
    if BUILDS not in head:
        raise ValueError(f"{SETTINGS} doesn't allow{BUILDS} any more: look at what it does in its place")
    _, heading, tail = parted(theirs)
    return (head.replace(BUILDS, "", 1) + heading + tail).encode()


def parted(skill):
    head, heading, tail = skill.decode().partition(PROGRAM)
    if not heading:
        raise ValueError(f"{SETTINGS} has no heading {PROGRAM.strip()!r}")
    return head, heading, tail


MADE = {MANIFEST: manifest, SERVER: server, HOOKS: hooks, SETTINGS: settings}


def made(ours=OURS, theirs=THEIRS):
    """{path: its bytes} of all that isn't written by hand."""
    if missing := LEFT_OUT - files(ours):
        raise ValueError(f"not in plugin/ any more: {', '.join(sorted(missing))}")
    found = {path: (ROOT / path).read_bytes() for path in PICTURES}
    for path in files(ours) - LEFT_OUT - OWN:
        body = (ours / path).read_bytes()
        own = theirs / path
        found[path] = MADE[path](body, own.read_bytes() if own.exists() else b"") if path in MADE else body
    return found


def main():
    new = made()
    for path in files(THEIRS) - set(new) - OWN:
        (THEIRS / path).unlink()
    for path, body in new.items():
        (THEIRS / path).parent.mkdir(parents=True, exist_ok=True)
        (THEIRS / path).write_bytes(body)


if __name__ == "__main__":
    main()
