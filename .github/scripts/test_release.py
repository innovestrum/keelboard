"""release.py and released_try.sh (ADR-0023), with a stand-in for `gh`, and what the workflows may do."""

import hashlib
import json
import os
import re
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock

import release
import test_get

COMMIT = "c" * 40
ENV = {"GITHUB_REF": "refs/heads/main", "GITHUB_SHA": COMMIT, "GITHUB_REPOSITORY": "some/where"}
SCRIPTS = Path(__file__).parent
WORKFLOWS = SCRIPTS.parent / "workflows"


class Release(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.numbers("1.2.3", "1.2.3")
        self.text = self.root / ".github/releases/1.2.3.md"
        self.text.parent.mkdir(parents=True)
        self.text.write_text("What is new\n")
        self.files = self.root / "programs"
        self.files.mkdir()
        for name in release.FILES:
            (self.files / name).write_bytes(name.encode())
        (self.files / release.TEXTS).write_text("What is in the ready-made programs of keelboard 1.2.3, and the licences of it.\nMIT\n")
        self.sums()
        # What GitHub has.
        self.tags, self.releases, self.is_green, self.made = [], [], True, None
        self.keeps = lambda made: made
        for patch in (mock.patch.object(release, "ROOT", self.root), mock.patch.object(release, "gh", self.gh),
                      mock.patch.dict(os.environ, ENV)):
            patch.start()
            self.addCleanup(patch.stop)

    def numbers(self, cargo, plugin):
        (self.root / "Cargo.toml").write_text(f'[package]\nname = "keelboard"\nversion = "{cargo}"\n[dependencies]\nserde = {{ version = "1" }}\n')
        manifest = self.root / "plugin/.claude-plugin/plugin.json"
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text(json.dumps({"name": "keelboard", "version": plugin} if plugin else {"name": "keelboard"}))

    def sums(self):
        lines = subprocess.run(["shasum", "-a", "256", *sorted(release.FILES - {release.SUMS})], cwd=self.files,
                               capture_output=True, check=True).stdout
        (self.files / release.SUMS).write_bytes(lines)

    def gh(self, *args):
        match args:
            case ["api", path] if "/git/matching-refs/tags/" in path:
                wanted = path.partition("matching-refs/")[2]
                return json.dumps([{"ref": f"refs/{tag}"} for tag in self.tags if tag.startswith(wanted)])
            case ["api", "--paginate", "--slurp", _]:
                return json.dumps([self.releases[:1], self.releases[1:]])
            case ["api", path] if "/actions/workflows/ci.yml/runs?" in path:
                self.assertIn(f"head_sha={COMMIT}&event=push&status=success", path)
                run = {"id": 7, "head_sha": COMMIT, "html_url": "run"}
                return json.dumps({"workflow_runs": [run] if self.is_green else []})
            case ["api", path] if path.endswith("/actions/runs/7/jobs?per_page=100"):
                return json.dumps({"total_count": 1, "jobs": [{"conclusion": "success", "steps": []}]})
            case ["release", "create", tag, *rest]:
                files, options = rest[:6], rest[6:]
                self.assertEqual(options, ["--draft", "--target", COMMIT, "--title", "keelboard 1.2.3",
                                           "--notes-file", str(self.text)])
                self.made = (tag, {Path(file).name for file in files})
                return "url"
            case ["release", "view", "v1.2.3", "--json", _]:
                assets = [{"name": name, "digest": f"sha256:{digest}"} for name, digest in release.digests(self.files).items()]
                return json.dumps(self.keeps({"isDraft": True, "targetCommitish": COMMIT, "url": "page", "assets": assets}))
        raise AssertionError(f"not expected: gh {args}")

    def refused(self, *words, number="1.2.3", after=False):
        with self.assertRaises(release.Refused) as why:
            release.draft(number, self.files)
        for word in words:
            self.assertIn(word, str(why.exception))
        self.assertEqual(self.made is not None, after)

    def test_leaves_a_draft_with_the_six_files_and_the_text(self):
        self.tags = ["tags/v1.2.30", "tags/v1.2.2"]
        self.releases = [{"tag_name": "v1.2.2", "draft": False}, {"tag_name": "v1.2.30", "draft": True}]
        self.assertEqual(release.draft("1.2.3", self.files), "page")
        self.assertEqual(self.made, ("v1.2.3", release.FILES))

    def test_only_from_main(self):
        with mock.patch.dict(os.environ, GITHUB_REF="refs/heads/feature/1-x"):
            self.refused("from main")

    def test_a_number_that_is_not_everywhere(self):
        for cargo, plugin, word in (("1.2.4", "1.2.3", "Cargo.toml says 1.2.4"), ("1.2.3", "1.2.2", "plugin.json says 1.2.2"),
                                    ("1.2.3-dev", "1.2.3", "Cargo.toml says 1.2.3-dev"), ("1.2.3", None, "plugin.json says None")):
            with self.subTest(word):
                self.numbers(cargo, plugin)
                self.refused(word)

    def test_what_is_no_number_of_a_release(self):
        for number in ("1.2.3-dev", "v1.2.3", "1.2", "01.2.3", "1.2.3\n", "", "$(id)", "../1.2.3"):
            with self.subTest(number):
                self.numbers(number, number)
                self.refused("no number of a release", number=number)

    def test_a_number_that_was_used(self):
        self.tags = ["tags/v1.2.3"]
        self.refused("a tag v1.2.3")
        self.tags = []
        for draft, word in ((True, "a draft v1.2.3"), (False, "a release v1.2.3")):
            with self.subTest(word):
                self.releases = [{"tag_name": "v1.2.4", "draft": False}, {"tag_name": "v1.2.3", "draft": draft, "html_url": "there"}]
                self.refused(word, "there")

    def test_a_release_without_a_text(self):
        self.text.write_text(" \n")
        self.refused("no text: .github/releases/1.2.3.md")
        self.text.unlink()
        self.refused("no text")

    def test_a_commit_that_is_not_green(self):
        self.is_green = False
        self.refused("no whole green run", COMMIT)

    def test_files_that_are_missing_too_many_or_damaged(self):
        for name in sorted(release.FILES):
            with self.subTest(name):
                file = self.files / name
                kept = file.read_bytes()
                file.unlink()
                self.refused(name)
                file.write_bytes(kept + b"x\n" if name != release.SUMS else kept.replace(b"a", b"b"))
                self.refused("doesn't fit")
                file.write_bytes(kept)
        (self.files / "another").touch()
        self.refused("another")

    def test_files_of_another_number(self):
        file = self.files / release.TEXTS
        file.write_text(file.read_text().replace("1.2.3", "1.2.3-dev"))
        self.sums()
        self.refused("of another number")

    def test_says_if_github_has_something_else(self):
        damaged = {"name": "keelboard-Linux-x86_64", "digest": "sha256:0"}
        for wrong in ({"isDraft": False}, {"targetCommitish": "main"}, {"assets": [damaged]}):
            with self.subTest(wrong):
                self.made, self.keeps = None, lambda made: made | wrong
                self.refused("Delete this draft: page", after=True)


class Released(unittest.TestCase):
    """What a user gets, from a place of its own. The program is a stand-in that program_try.sh is content with."""

    PROGRAM = b"""#!/bin/sh
case "${1:-}" in
--version) echo keelboard 9.9.9 ;;
mine) [ -e "$KEELBOARD_DATA_DIR/up" ] && echo try-1 ;;
push) cat >/dev/null ;;
*)  up="$KEELBOARD_DATA_DIR/up"
    trap 'rm "$up"; exit 0' TERM
    mkdir -p "$KEELBOARD_DATA_DIR"
    : >"$up"
    while :; do sleep 0.1; done ;;
esac
"""

    # The certificate and the files are made as for get.sh.
    certificate, offer = test_get.Get.certificate, test_get.Get.offer

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.trusted = self.certificate("ours")
        self.url, self.place = test_get.serve(self, self.trusted)
        self.offer(self.PROGRAM)

    def look(self, number):
        env = {"HOME": str(self.root / "home"), "PATH": test_get.PATH, "KEELBOARD_DOWNLOAD_URL": self.url,
               "CURL_CA_BUNDLE": str(self.trusted), "no_proxy": "*", "TRY_WAIT": "0", "TMPDIR": str(self.root)}
        return subprocess.run([SCRIPTS / "released_try.sh", number], env=env, capture_output=True, text=True, timeout=60)

    def test_gets_and_tries_the_program(self):
        done = self.look("9.9.9")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("ok: keelboard 9.9.9", done.stdout)
        self.assertFalse((self.root / "home").exists())

    def test_says_that_users_get_another_one_or_none(self):
        self.assertIn("::error::Release 9.9.10 is public, but", self.look("9.9.10").stderr)
        self.place.files = {}
        done = self.look("9.9.9")
        self.assertIn("::error::Release 9.9.9 is public, but", done.stderr)
        self.assertEqual(done.returncode, 1)


class Workflows(unittest.TestCase):
    """Threat model: catches a right or an action that somebody adds without a thought. It reads lines, not YAML, so it
    doesn't stop somebody who hides one. Review holds that, and the change to this file: a job that needs another right
    is named here, with why it has it."""

    def texts(self):
        return {path.name: path.read_text(encoding="utf-8") for path in WORKFLOWS.iterdir()}

    def hold_rights(self, texts):
        may = re.compile(r"""[\w-]+['"]?\s*:\s*['"]?write(?:-all)?\b""")
        found = {name: may.findall(text) for name, text in texts.items() if may.search(text)}
        self.assertEqual(found, {"release.yml": ["contents: write"], "codeql.yml": ["security-events: write"],
                                 "registry.yml": ["id-token: write"]})
        for name, job in (("release.yml", "draft"), ("registry.yml", "publish")):
            its = re.search(rf"\n  {job}:\n((?: {{4}}.*\n|\n)+)", texts[name])[1]
            self.assertTrue(may.search(its), name)
            self.assertIn("persist-credentials: false", its)

    def test_only_the_draft_may_write_contents_codeql_its_findings_and_the_registry_job_prove_who_we_are(self):
        self.hold_rights(self.texts())

    def test_a_second_job_that_could_prove_who_we_are_is_refused(self):
        right = "    permissions:\n      id-token: write\n"
        for name in ("registry.yml", "ci.yml", "release.yml"):
            with self.subTest(name), self.assertRaises(AssertionError):
                self.hold_rights(self.texts() | {name: self.texts()[name] + "  another:\n" + right})
        without = self.texts()["registry.yml"].replace("      id-token: write\n", "")
        for_all = without.replace("\njobs:", "\n  id-token: write\njobs:")
        for moved in (for_all, without + "  another:\n" + right, without.replace("\njobs:\n", "\njobs:\n  another:\n" + right)):
            with self.subTest(moved), self.assertRaises(AssertionError):
                self.hold_rights(self.texts() | {"registry.yml": moved})

    def test_the_marketplace_names_a_tag_that_is_there(self):
        """Or nobody could install the plugin. Which tag it has to be: tests/plugin.rs."""
        marketplace = json.loads((SCRIPTS.parents[1] / ".claude-plugin/marketplace.json").read_text(encoding="utf-8"))
        source = marketplace["plugins"][0]["source"]
        if source != "./plugin":
            tags = subprocess.run(["git", "tag"], cwd=SCRIPTS, capture_output=True, text=True, check=True).stdout.split()
            self.assertIn(source["ref"], tags, "not published, or `git fetch --tags` is missing here")

    def test_every_action_is_pinned_to_a_commit_and_what_goes_out_needs_only_those_of_github(self):
        pinned = r"@[0-9a-f]{40} # v[0-9.]+"
        ours = rf"\./\.github/workflows/programs\.yml|actions/[a-z-]+{pinned}"
        for name, text in self.texts().items():
            used = re.findall(r"uses['\"]?\s*:\s*(.*)", text)
            self.assertTrue(used, name)
            for one in used:
                allowed = ours if name in ("programs.yml", "registry.yml", "release.yml", "released.yml") else rf"[\w./-]+{pinned}"
                self.assertRegex(one, rf"^({allowed})$", name)


class Registry(unittest.TestCase):
    """The commands of registry.yml, with stand-ins for `curl` and the publisher."""

    PUBLISHER = """#!/bin/sh
echo "$*" >>"$RUNNER_TEMP/calls"
[ "$1" != "$FAILS" ]
"""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.program("mcp-publisher", self.PUBLISHER)
        subprocess.run(["tar", "czf", "there.tar.gz", "mcp-publisher"], cwd=self.root, check=True)
        (self.root / "mcp-publisher").unlink()
        self.program("curl", '#!/bin/sh\necho fetch >>"$RUNNER_TEMP/calls"\ncp "$RUNNER_TEMP/there.tar.gz" "$RUNNER_TEMP/publisher.tar.gz"\n')
        self.workflow = (WORKFLOWS / "registry.yml").read_text(encoding="utf-8")

    def program(self, name, text):
        (self.root / name).write_text(text)
        (self.root / name).chmod(0o755)

    def calls(self, ref="refs/heads/main", fails="", damaged=False):
        """What was called, and whether the job is green."""
        (self.root / "calls").write_text("")
        digest = hashlib.sha256((self.root / "there.tar.gz").read_bytes()).hexdigest()
        env = {"PATH": f"{self.root}:{os.environ['PATH']}", "RUNNER_TEMP": str(self.root), "GITHUB_REF": ref, "FAILS": fails,
               "URL": "https://127.0.0.1", "SHA256": "0" * 64 if damaged else digest}
        commands = textwrap.dedent(self.workflow.partition("        run: |\n")[2])
        done = subprocess.run(["bash", "-e", "-c", commands], env=env, capture_output=True, text=True, timeout=60)
        return (self.root / "calls").read_text().splitlines(), done.returncode == 0

    def test_validates_before_it_signs_in_and_publishes(self):
        steps = ["fetch", "validate server.json", "login github-oidc", "publish --skip-existing server.json"]
        self.assertEqual(self.calls(), (steps, True))
        for n, fails in enumerate(("validate", "login", "publish"), 2):
            with self.subTest(fails):
                self.assertEqual(self.calls(fails=fails), (steps[:n], False))

    def test_only_from_main_and_only_by_hand(self):
        for ref in ("refs/heads/feature/1-x", "refs/tags/main", "refs/pull/1/merge"):
            with self.subTest(ref):
                self.assertEqual(self.calls(ref=ref), ([], False))
        self.assertIn("\non:\n  workflow_dispatch:\npermissions:\n", self.workflow)

    def test_a_publisher_that_is_not_the_one_we_looked_at_is_never_started(self):
        self.assertEqual(self.calls(damaged=True), (["fetch"], False))
        self.assertRegex(self.workflow, r"URL: https://github\.com/modelcontextprotocol/registry/releases/download/v[0-9.]+/\S+\n"
                                        r" +SHA256: [0-9a-f]{64}\n")

    def test_the_entry_leads_to_a_part_of_our_document_that_is_there(self):
        """The entry of a version stays as it is, so the heading has to."""
        root = SCRIPTS.parents[1]
        url = json.loads((root / "server.json").read_text(encoding="utf-8"))["websiteUrl"]
        path, _, part = url.removeprefix("https://github.com/innovestrum/keelboard/blob/main/").partition("#")
        headings = re.findall(r"^#+ (.+)$", (root / path).read_text(encoding="utf-8"), re.MULTILINE)
        self.assertIn(part, [heading.lower().replace(" ", "-") for heading in headings])


if __name__ == "__main__":
    unittest.main()
