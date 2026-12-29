"""directory-plugin/ (ADR-0033) is what directory_plugin.py makes of plugin/, and nothing in it fetches or installs.

Threat model of `fetches`. Must catch: what somebody brings along without a thought, in any file of the folder, a new one
too. A script of ours that fetches, copied over; a command that downloads or installs, in a script, a hook, the module or a
skill, also one that a skill only tells Claude to run; another address than this computer's in something that runs; a file
that nobody can read through; a file by which Claude Code itself installs packages. The one line that the user runs has to
be in install.txt and the README, letter for letter, and nowhere else.
Lets through: the name that every SVG begins with, which has the form of an address and which nobody asks; a WebP picture
inside an SVG, whose letters say nothing; who hides it on purpose, such as a command put together from pieces; what the program itself does once the
user has installed it. Review holds the first, and the README says the second.
Stdlib only.
"""

import json
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import directory_plugin as d

LINE = "install.txt"
COMMAND = re.compile(
    r"(?i)\b(curl|wget|fetch|webfetch|aria2c|ssh|scp|sftp|rsync|telnet|nc|dev/tcp|s_client|urllib|requests|git|gh|svn|npm|npx|pnpm|yarn|bunx?|deno|pip3?|pipx|uvx?|poetry|conda|gem|cargo"
    r"|rustup|brew|port install|apt|apt-get|dnf|yum|apk|zypper|pacman|snap|nix|xcode-select|go (get|install)|docker (run|pull|build|compose)|get\.sh|install\.sh"
    r"|claude plugin (install|update|marketplace)|eval|base64)\b")
ADDRESS = re.compile(r"\b(?:https?|wss?|ftp|file)://([^\s\"'`)>\]]*)")
HERE = re.compile(r"(localhost|127\.0\.0\.1)([:/].*)?")
# A person can follow it. Nothing runs these files.
READ_ONLY = ("README.md", d.MANIFEST)
LINKS = re.compile(r"(github\.com/innovestrum|code\.claude\.com/docs)(/.*)?")
PACKAGES = re.compile(r"(.*/)?(package(-lock)?\.json|npm-shrinkwrap\.json|bun\.lockb?|pyproject\.toml|uv\.lock|requirements.*\.txt)")
# Not an address: the name of a language.
SVG = 'xmlns="http://www.w3.org/2000/svg"'
# A picture inside a picture, and nothing else that such an address can hold.
WEBP = re.compile(r'href="data:image/webp;base64,[A-Za-z0-9+/]+=*"')
DATA = re.compile(r"(?i)\bdata:[\w.+-]*[/;,][\w.+/-]*")
PNG = b"\x89PNG\r\n\x1a\n"


def fetches(path, body, line):
    """What in this file fetches or installs something, or could."""
    if PACKAGES.fullmatch(path):
        return [path]
    if body.startswith(PNG) and path.endswith(".png"):
        return []
    try:
        text = body.decode()
    except UnicodeDecodeError:
        return [f"{path} is no text"]
    text = text.replace(SVG, "")
    if path.endswith(".svg"):
        text = WEBP.sub("", text)
    if path in (LINE, "README.md"):
        text = text.replace(line, "", 1)
    # The README links to the scripts that the line runs, and says what they do.
    commands = re.sub(r"`(get|install)\.sh`|\]\([^)]*\)", "", text) if path == "README.md" else text
    found = [match[0] for match in COMMAND.finditer(commands)]
    links = path in READ_ONLY or path.endswith("/SKILL.md")
    return found + DATA.findall(text) + [address for address in ADDRESS.findall(text)
                    if not HERE.fullmatch(address) and not (links and LINKS.fullmatch(address))]


class Made(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.ours, self.theirs = Path(temp.name, "plugin"), Path(temp.name, "directory-plugin")
        shutil.copytree(d.OURS, self.ours)
        shutil.copytree(d.THEIRS, self.theirs)

    def committed(self):
        return {path: (self.theirs / path).read_bytes() for path in d.files(self.theirs) - d.OWN}

    def test_the_folder_is_what_the_script_makes(self):
        new, there = d.made(), self.committed()
        wrong = sorted(path for path in new.keys() | there.keys() if new.get(path) != there.get(path))
        self.assertEqual(wrong, [], "run .github/scripts/directory_plugin.py")
        self.assertEqual(d.OWN - d.files(self.theirs), set())

    def test_a_change_of_one_only_is_found(self):
        for path, old in (("run.sh", b"keelboard"), ("hooks/register.js", b"keelboard"), (d.MANIFEST, b"MIT"), (d.SERVER, b"mcp\""), (d.HOOKS, b"chat"),
                          (d.SETTINGS, b"keelboard"), ("skills/new/SKILL.md", b"")):
            for folder in (self.ours, self.theirs):
                with self.subTest(path, folder=folder.name):
                    file = folder / path
                    before = file.read_bytes() if file.exists() else None
                    file.parent.mkdir(exist_ok=True)
                    file.write_bytes((before or b"").replace(old, b"new" + old, 1))
                    self.assertFalse(d.made(self.ours, self.theirs) == self.committed())
                    file.unlink() if before is None else file.write_bytes(before)
        self.assertTrue(d.made(self.ours, self.theirs) == self.committed())

    def test_what_claude_code_writes_there_does_not_go_over(self):
        for folder in (self.ours, self.theirs):
            (folder / "tsconfig.json").write_text("{}")
            (folder / ".claude-plugin/types").mkdir(exist_ok=True)
            (folder / ".claude-plugin/types/tsconfig.json").write_text("{}")
        self.assertTrue(d.made(self.ours, self.theirs) == self.committed() == d.made())

    def test_no_commit_has_a_file_that_the_script_and_these_tests_pass_over(self):
        for folder in (d.OURS, d.THEIRS):
            there = subprocess.run(["git", "ls-files", "-z"], cwd=folder, check=True, capture_output=True, text=True).stdout
            self.assertEqual(set(there.split("\0")[:-1]) - d.files(folder), set())

    def test_the_sign_in_the_pane_is_that_of_the_page(self):
        sign = (d.ROOT / "assets/icon.svg").read_text(encoding="utf-8").strip()
        self.assertIn(f"`{sign}`", (d.OURS / "hooks/no-program.js").read_text(encoding="utf-8"))

    def test_no_text_is_as_large_as_the_directory_refuses(self):
        """Its checklist (2026-12-29) counts an SVG among these."""
        for path in d.files(d.THEIRS):
            if not re.search(r"(?i)\.(png|jpe?g|gif|webp|woff2?|ttf|otf)$", path):
                self.assertLess((d.THEIRS / path).stat().st_size, 256 * 1024, path)

    def test_the_readme_shows_each_picture_in_the_way_that_the_directory_draws(self):
        readme = (d.THEIRS / "README.md").read_text(encoding="utf-8")
        shown = re.findall(r"!\[[^\]]+\]\(([^)\s]+)\)", readme)
        self.assertEqual(sorted(shown), sorted(path for path in d.files(d.THEIRS) if path.startswith("assets/")))
        self.assertNotRegex(readme, r"(?i)<(img|picture|source|svg|image)\b")

    def test_what_is_the_same_says_nothing_of_a_download(self):
        """A text that was right in plugin/ only."""
        for path in ("run.sh", "skills/ask/SKILL.md"):
            self.assertNotRegex((d.OURS / path).read_text(encoding="utf-8"), r"(?i)get\.sh|download|fetch")


class FetchesNothing(unittest.TestCase):
    line = (d.THEIRS / LINE).read_text(encoding="utf-8").strip()

    def test_no_file_fetches_or_installs(self):
        for path in d.files(d.THEIRS):
            with self.subTest(path):
                self.assertEqual(fetches(path, (d.THEIRS / path).read_bytes(), self.line), [])

    def test_the_line_is_one_and_the_readme_has_the_same(self):
        self.assertNotIn("\n", self.line)
        self.assertEqual((d.THEIRS / LINE).read_text(encoding="utf-8"), self.line + "\n")
        # Whole in a window of 80 columns: Claude Code puts five spaces before it and breaks what is longer.
        self.assertLessEqual(len(self.line), 75)
        self.assertIn(f"\n```sh\n{self.line}\n```\n", (d.THEIRS / "README.md").read_text(encoding="utf-8"))

    def test_finds_what_ours_fetches_with(self):
        for path in ("get.sh", "first-start.sh", d.SETTINGS):
            self.assertTrue(fetches(path, (d.OURS / path).read_bytes(), self.line), path)

    def test_finds_the_usual_ways(self):
        for path, text in (("run.sh", self.line), ("run.sh", 'sh "${0%/*}/get.sh"'), ("new.sh", "wget -q x"), ("new.sh", "docker compose pull"), ("new.sh", "exec 3<>/dev/tcp/host/80"),
                           ("new.sh", "ssh host cat x"), ("new.sh", "python3 -c 'import urllib.request'"), ("new.sh", "go get x"),
                           ("skills/ask/SKILL.md", "use WebFetch"), ("a/b.js", "await fetch(there)"),
                           ("a/b.js", "import('https://example.org/a.js')"), ("a/b.js", "$.http.stream('https://github.com/innovestrum/x')"),
                           ("a/b.js", '<svg xmlns="http://www.w3.org/2000/svg"><image href="http://www.w3.org/2000/svg"/>'),
                           (".mcp.json", '"command": "npx"'), (d.HOOKS, "brew install keelboard"), ("skills/ask/SKILL.md", "run `cargo install keelboard`"),
                           (d.SETTINGS, f"run {self.line}"), ("README.md", f"{self.line}\n{self.line}"), ("README.md", "[more](https://example.org)"),
                           ("assets/a.svg", '<a href="data:text/html;base64,PGI+"/>'), ("assets/a.svg", '<image href="data:image/svg+xml,x"/>'),
                           ("assets/a.svg", '<image href="data:image/webp;base64,UklG" x="https://example.org"/>'),
                           ("a/b.js", 'href="data:image/webp;base64,UklG"'), ("a/b.js", "import('data:text/javascript,x')"),
                           ("package.json", "{}")):
            with self.subTest(path, text=text):
                self.assertTrue(fetches(path, text.encode(), self.line))
        self.assertTrue(fetches("bin/keelboard", b"\x7fELF\xff\xfe", self.line))
        self.assertEqual(fetches("assets/a.svg", b'<image href="data:image/webp;base64,UklG/git/nc+uv=="/>', self.line), [])
        self.assertEqual(fetches("run.sh", b"exec keelboard mcp # http://127.0.0.1:8080", self.line), [])

    def test_the_manifest_names_this_computer_only(self):
        manifest = json.loads((d.THEIRS / d.MANIFEST).read_text(encoding="utf-8"))
        self.assertEqual(manifest["network"]["hosts"], ["127.0.0.1", "localhost"])


if __name__ == "__main__":
    unittest.main()
