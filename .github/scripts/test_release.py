"""release.py and released_try.sh (ADR-0023), with a stand-in for `gh`, and what the workflows may do."""

import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock

import release
import test_get

COMMIT = "c" * 40
WITH_SUMS = "d" * 40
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
        self.keeps = self.compares = lambda made: made
        self.branches, self.named = {}, None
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
            case ["api", path] if path.endswith(f"/git/commits/{COMMIT}"):
                return json.dumps({"tree": {"sha": "tree of the built one"}})
            case ["api", path, *fields] if path.endswith("/git/trees"):
                given = dict(field.split("=", 1) for field in fields[1::2])
                self.named = given.pop("tree[][content]")
                self.assertEqual(given, {"base_tree": "tree of the built one", "tree[][path]": "plugin/program.txt",
                                         "tree[][mode]": "100644", "tree[][type]": "blob"})
                return json.dumps({"sha": "new tree"})
            case ["api", path, "-f", message, "-f", "tree=new tree", "-f", parent] if path.endswith("/git/commits"):
                self.assertEqual((message, parent), ("message=chore: name the programs of 1.2.3, built from ccccccc",
                                                     f"parents[]={COMMIT}"))
                return json.dumps({"sha": WITH_SUMS})
            case ["api", path] if "/git/matching-refs/heads/" in path:
                wanted = "refs/" + path.partition("matching-refs/")[2]
                return json.dumps([{"ref": branch} for branch in self.branches if branch.startswith(wanted)])
            case ["api", path, "-f", ref, "-f", sha] if path.endswith("/git/refs"):
                branch = ref.removeprefix("ref=")
                self.assertNotIn(branch, self.branches)
                self.branches[branch] = sha.removeprefix("sha=")
                return "{}"
            case ["api", path, "-X", "PATCH", "-f", sha, "-F", "force=true"]:
                self.branches["refs/" + path.partition("/git/refs/")[2]] = sha.removeprefix("sha=")
                return "{}"
            case ["api", path] if path.endswith(f"/compare/{COMMIT}...{WITH_SUMS}"):
                blob = subprocess.run(["git", "hash-object", "--stdin"], input=self.named.encode(), capture_output=True, check=True).stdout
                files = [{"filename": "plugin/program.txt", "sha": blob.decode().strip()}]
                return json.dumps(self.compares({"ahead_by": 1, "behind_by": 0, "files": files}))
            case ["release", "create", tag, *rest]:
                files, options = rest[:6], rest[6:]
                self.assertEqual(options, ["--draft", "--target", WITH_SUMS, "--title", "keelboard 1.2.3",
                                           "--notes-file", str(self.text)])
                self.made = (tag, {Path(file).name for file in files})
                return "url"
            case ["release", "view", "v1.2.3", "--json", _]:
                assets = [{"name": name, "digest": f"sha256:{digest}"} for name, digest in release.digests(self.files).items()]
                return json.dumps(self.keeps({"isDraft": True, "targetCommitish": WITH_SUMS, "url": "page", "assets": assets}))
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

    def test_the_plugin_of_the_release_names_its_programs(self):
        self.branches = {"refs/heads/release/1.2.30": "another"}
        release.draft("1.2.3", self.files)
        self.assertEqual(self.branches, {"refs/heads/release/1.2.30": "another", "refs/heads/release/1.2.3": WITH_SUMS})
        lines = [line.split() for line in self.named.splitlines() if not line.startswith("#")]
        found = release.digests(self.files)
        del found[release.SUMS]
        self.assertEqual({name: value for value, name in lines}, {"version": "1.2.3"} | found)

    def test_a_branch_that_a_broken_run_left_is_set_anew(self):
        self.branches = {"refs/heads/release/1.2.3": "of a run before"}
        release.draft("1.2.3", self.files)
        self.assertEqual(self.branches, {"refs/heads/release/1.2.3": WITH_SUMS})

    def test_no_draft_of_a_commit_that_changes_anything_else(self):
        another = {"filename": "plugin/get.sh", "sha": "0"}
        for wrong in (lambda found: found | {"files": [*found["files"], another]}, lambda found: found | {"ahead_by": 2},
                      lambda found: found | {"behind_by": 1}, lambda found: found | {"files": []},
                      lambda found: found | {"files": [found["files"][0] | {"sha": "0"}]}):
            self.compares = wrong
            self.refused("in something else than plugin/program.txt")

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


class Fits(unittest.TestCase):
    """On main, the plugin against the release that the marketplace names."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.digests = {name: hashlib.sha256(name.encode()).hexdigest() for name in release.FILES}
        self.file = self.root / release.NAMED
        self.file.parent.mkdir()
        self.right = release.named("1.2.3", self.digests)
        self.file.write_text(self.right)
        self.in_tag = self.right.replace("Never by hand", "In other words")
        self.marketplace = self.root / ".claude-plugin/marketplace.json"
        self.marketplace.parent.mkdir()
        self.hands_out("v1.2.3")
        for patch in (mock.patch.object(release, "ROOT", self.root), mock.patch.object(release, "gh", self.gh),
                      mock.patch.dict(os.environ, ENV)):
            patch.start()
            self.addCleanup(patch.stop)

    def hands_out(self, tag):
        self.marketplace.write_text(json.dumps({"plugins": [{"source": {"ref": tag}}]}))

    def gh(self, *args):
        if args == ("api", "repos/some/where/contents/plugin/program.txt?ref=v1.2.3"):
            return json.dumps({"content": base64.encodebytes(self.in_tag.encode()).decode()})
        self.assertIn(args, [("api", f"repos/some/where/releases/tags/{tag}") for tag in ("v1.2.3", "v0.1.0")])
        return json.dumps({"assets": [{"name": name, "digest": f"sha256:{digest}"} for name, digest in self.digests.items()]})

    def test_takes_the_files_of_the_release_and_no_others(self):
        self.assertIn("names the programs of v1.2.3", release.fits())
        right, one = self.right, self.digests["keelboard-Linux-x86_64"]
        for wrong in (right.replace("1.2.3", "1.2.4"), right.replace(one, "0" * 64), right.replace(f"{one}  keelboard-Linux-x86_64\n", "")):
            self.assertNotEqual(wrong, right)
            for here, in_tag, where in ((wrong, right, "here"), (right, wrong, "in the tag v1.2.3")):
                with self.subTest(wrong=wrong, where=where):
                    self.file.write_text(here)
                    self.in_tag = in_tag
                    with self.assertRaisesRegex(release.Refused, f"program.txt {where} isn't right"):
                        release.fits()

    def test_the_plugin_of_0_1_0_has_no_checksums(self):
        self.hands_out("v0.1.0")
        self.file.write_text(release.named("0.1.0", self.digests))
        self.assertIn("names the programs of v0.1.0", release.fits())


class Released(unittest.TestCase):
    """What a user gets, from a place of its own. The program is a stand-in that program_try.sh is content with."""

    PROGRAM = b"""#!/bin/sh
case "${1:-}" in
--version) echo keelboard 9.9.9 ;;
list-asks) [ -e "$KEELBOARD_DATA_DIR/up" ] && echo try-1 ;;
create-or-update-ask) cat >/dev/null ;;
*)  up="$KEELBOARD_DATA_DIR/up"
    trap 'rm "$up"; exit 0' TERM
    mkdir -p "$KEELBOARD_DATA_DIR"
    : >"$up"
    while :; do sleep 0.1; done ;;
esac
"""

    # The certificate, the files and the plugin are made as for get.sh.
    certificate, offer = test_get.Get.certificate, test_get.Get.offer
    plugin, names = test_get.Get.plugin, test_get.Get.names

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.trusted = self.certificate("ours")
        self.url, self.place = test_get.serve(self, self.trusted)
        self.version = "9.9.9"
        self.plugin()
        self.offer(self.PROGRAM)
        self.scripts = self.root / ".github/scripts"
        self.scripts.mkdir(parents=True)
        for name in ("released_try.sh", "program_try.sh"):
            shutil.copy(SCRIPTS / name, self.scripts)

    def run_here(self, *command):
        env = {"HOME": str(self.root / "home"), "PATH": test_get.PATH, "KEELBOARD_DOWNLOAD_URL": self.url,
               "CURL_CA_BUNDLE": str(self.trusted), "no_proxy": "*", "TRY_WAIT": "0", "TMPDIR": str(self.root)}
        return subprocess.run(command, env=env, capture_output=True, text=True, timeout=60)

    def look(self, number):
        return self.run_here(self.scripts / "released_try.sh", number)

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

    def test_the_plugin_of_0_1_0_gets_a_later_release(self):
        """It takes the newest one, with the checksums beside it, until its user has a later plugin."""
        old = subprocess.run(["git", "show", "v0.1.0:plugin/get.sh"], cwd=SCRIPTS, capture_output=True, check=True).stdout
        self.script.write_bytes(old)
        (self.script.parent / "program.txt").unlink()
        self.place.files = {name: b"another one" for name in release.FILES} | self.place.files
        self.place.files[release.SUMS] = test_get.sums({n: b for n, b in self.place.files.items() if n != release.SUMS}).encode()
        done = self.run_here("/bin/sh", self.script)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.root / "home/.local/bin/keelboard").read_bytes(), self.PROGRAM)
        del self.place.files[release.SUMS]
        self.assertEqual(self.run_here("/bin/sh", self.script).returncode, 3)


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
