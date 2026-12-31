import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import what_changed as w


class Documents(unittest.TestCase):
    def test_documents(self):
        for path in ["README.md", "AGENTS.md", "SECURITY.md", "docs/run.md", "docs/decisions/0001-a.md",
                     ".claude/skills/a/SKILL.md", "assets/page.png"]:
            self.assertTrue(w.is_document(path), path)

    def test_what_a_test_or_a_user_gets_is_code(self):
        for path in ["docs/examples/free-delivery.html", "plugin/skills/ask/SKILL.md", "plugin/README.md", "schema/a.md",
                     "src/docs/a.md", "src/templates/guide.txt", ".github/licences/README.md", ".claude/settings.json",
                     "tests/docs/a.md", "x/README.md", "README.md.rs", "docs/a.md\n", "docs/", "Cargo.lock", "LICENSE"]:
            self.assertFalse(w.is_document(path), path)


class GitHub:
    """Its record of runs: per commit the event and the jobs."""

    def __init__(self):
        self.runs = {}

    def ran(self, commit, event="pull_request", look="success", **others):
        steps = [{"name": w.STEP, "conclusion": look}]
        jobs = [{"conclusion": "success", "steps": steps}]
        jobs += [{"conclusion": end, "steps": []} for end in ({"rust": "success"} | others).values()]
        self.runs[commit] = (event, jobs)

    def ask(self, path):
        if "/jobs" in path:
            _, jobs = self.runs[path.split("/")[2]]
            return {"total_count": len(jobs), "jobs": jobs}
        commit, event = [part.split("=")[1] for part in path.split("?")[1].split("&")[:2]]
        found = self.runs.get(commit, (None,))[0] == event
        return {"workflow_runs": [{"id": commit, "head_sha": commit, "html_url": f"run-of-{commit}"}] if found else []}


class Look(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(folder.name)
        self.git("init", "-q", "-b", "main")
        self.github = GitHub()
        self.base = self.commit("src/a.rs", "README.md", "docs/a.md")
        self.git("switch", "-q", "-c", "feature")

    def git(self, *args):
        names = [f"GIT_{who}_{what}=t" for who in ("AUTHOR", "COMMITTER") for what in ("NAME", "EMAIL")]
        return subprocess.run(["env", *names, "GIT_CONFIG_GLOBAL=/dev/null", "git", *args], check=True, capture_output=True,
                              text=True).stdout.strip()

    def commit(self, *paths):
        for path in paths:
            Path(path).parent.mkdir(parents=True, exist_ok=True)
            with open(path, "a", encoding="utf-8") as file:
                file.write("line\n")
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", "x")
        return self.git("rev-parse", "HEAD")

    def runs_everything(self, ask=None):
        """What the run for a push of `feature` as it is now would do, on the commit that GitHub makes for it."""
        head = self.git("rev-parse", "feature")
        self.git("switch", "-q", "--detach", "main")
        self.git("merge", "-q", "--no-ff", "-m", "merge", head)
        merge = self.git("rev-parse", "HEAD")
        self.git("switch", "-q", "feature")
        code, self.why = w.look(merge, head, ask or self.github.ask)
        return code

    def test_documents_after_a_whole_green_run(self):
        tested = self.commit("src/a.rs")
        self.github.ran(tested)
        self.commit("docs/a.md")
        self.commit("README.md", "assets/a.png")
        self.assertFalse(self.runs_everything(), self.why)
        self.assertIn(f"run-of-{tested}", self.why)

    def test_code_and_then_documents(self):
        self.github.ran(self.base, "push")
        self.github.ran(self.commit("src/a.rs"))
        untested = self.commit("src/a.rs")
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything())
        # Its run was red, cancelled or left something out.
        for end in ["failure", "cancelled", "skipped", None]:
            self.github.ran(untested, page=end)
            self.assertTrue(self.runs_everything(), end)
        self.github.ran(untested)
        self.assertFalse(self.runs_everything(), self.why)

    def test_a_run_that_skipped_proves_nothing_for_the_next(self):
        self.commit("src/a.rs")
        self.github.ran(self.commit("docs/a.md"), rust="skipped", green="success")
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything())

    def test_weakened_checks_that_are_taken_back(self):
        self.commit("src/a.rs")
        self.github.ran(self.commit(".github/workflows/ci.yml"))
        self.git("revert", "--no-edit", "HEAD")
        self.assertTrue(self.runs_everything())

    def test_code_that_moves_to_the_documents(self):
        self.github.ran(self.commit("docs/a.md"))
        self.git("mv", "src/a.rs", "docs/b.md")
        self.commit()
        self.assertTrue(self.runs_everything())

    def test_a_base_that_moved(self):
        self.github.ran(self.commit("src/a.rs"))
        self.commit("docs/a.md")
        self.git("switch", "-q", "main")
        self.commit("src/b.rs")
        self.git("switch", "-q", "feature")
        self.assertTrue(self.runs_everything())

    def test_a_branch_that_was_behind_when_it_was_green(self):
        self.git("switch", "-q", "main")
        self.commit("src/b.rs")
        self.git("switch", "-q", "feature")
        self.github.ran(self.commit("src/a.rs"))
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything())

    def test_a_rebase_and_a_force_push(self):
        self.github.ran(self.commit("src/a.rs"))
        self.git("commit", "-q", "--amend", "-m", "other")
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything())

    def test_a_pull_request_of_documents_alone(self):
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything())
        self.github.ran(self.base, "push", look="skipped", page="failure")
        self.assertTrue(self.runs_everything())
        self.github.ran(self.base, "push", look="skipped")
        self.assertFalse(self.runs_everything(), self.why)

    def test_a_run_against_another_base(self):
        self.github.ran(self.commit("src/a.rs"), look="skipped")
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything())

    def test_more_jobs_than_one_answer_holds(self):
        self.github.ran(self.commit("src/a.rs"))
        self.commit("docs/a.md")
        self.assertTrue(self.runs_everything(lambda path: self.github.ask(path) | {"total_count": 101}))

    def test_an_api_that_is_down(self):
        self.github.ran(self.commit("src/a.rs"))
        self.commit("docs/a.md")

        def down(path):
            raise subprocess.CalledProcessError(1, "gh")
        self.assertTrue(self.runs_everything(down))
        self.assertTrue(self.runs_everything(lambda path: {"message": "Server Error"}))

    def test_a_head_that_isnt_the_one_checked_out(self):
        self.github.ran(self.commit("src/a.rs"))
        self.runs_everything()
        self.assertTrue(w.look("feature", self.base, self.github.ask)[0])

    def test_hide_takes_the_documents_and_nothing_else(self):
        self.commit("plugin/skills/ask/SKILL.md", "docs/examples/a.html", "assets/a.png", ".claude/a.md")
        w.hide()
        left = {str(path) for path in Path(".").rglob("*") if path.is_file() and ".git" not in path.parts}
        self.assertEqual(left, {"src/a.rs", "plugin/skills/ask/SKILL.md", "docs/examples/a.html"})


if __name__ == "__main__":
    unittest.main()
