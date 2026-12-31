"""The job `green` of ci.yml, the one that `main` requires for all of that file.

Threat model: catches a job that somebody adds and forgets there, and a decision that lets a red or missing job pass. It
reads lines, not YAML, and holds a job to the way they are written today; a PR that weakens both files is for review."""

import json
import os
import re
import subprocess
import sys
import textwrap
import unittest
from pathlib import Path

CI = Path(__file__).resolve().parent.parent / "workflows" / "ci.yml"


def jobs_of(text):
    """Each job's name and its lines."""
    parts = re.split(r"^  (?![ #])(.+?):.*\n", text.partition("\njobs:\n")[2], flags=re.M)
    return dict(zip(parts[1::2], parts[2::2]))


def needs_of(job):
    found = re.search(r"^    needs: (.+)$", job, re.M)
    return re.findall(r"[\w-]+", found[1]) if found else []


class Green(unittest.TestCase):
    def setUp(self):
        self.text = CI.read_text(encoding="utf-8")
        self.jobs = jobs_of(self.text)
        self.green = self.jobs.pop("green")

    def hold_needs(self, text):
        jobs = jobs_of(text)
        self.assertCountEqual(needs_of(jobs.pop("green")), jobs)

    def is_green(self, code="", **results):
        """What the job says, where every job that isn't named succeeded."""
        needs = {name: {"result": results.get(name, "success"), "outputs": {}} for name in self.jobs}
        if code:
            needs["changes"]["outputs"]["code"] = code
        script = textwrap.dedent(self.green.partition("        run: |\n")[2])
        done = subprocess.run([sys.executable, "-c", script], env=os.environ | {"NEEDS": json.dumps(needs)},
                              capture_output=True, text=True, timeout=60)
        if done.returncode:  # by its own word, not by a mistake in it
            self.assertRegex(done.stderr, r"\ANot green: [\w, -]+\n\Z")
        return done.returncode == 0

    def test_needs_every_other_job(self):
        self.hold_needs(self.text)
        with self.assertRaises(AssertionError):
            self.hold_needs(self.text + "  another:\n    runs-on: ubuntu-latest\n")

    def test_always_reports_under_its_name(self):
        self.assertIn("\n    if: always()\n", "\n" + self.green)
        self.assertNotRegex(self.green, r"(?m)^    (name|strategy|continue-on-error):")
        # A job that may fail tells the others that it succeeded.
        self.assertNotIn("continue-on-error", self.text)

    def test_all_that_ran_succeeded(self):
        for code in ["", "true", "false"]:
            self.assertTrue(self.is_green(code), code)

    def test_a_job_that_did_not_succeed(self):
        for name in self.jobs:
            for result in ["failure", "cancelled", ""]:
                for code in ["", "true", "false"]:
                    with self.subTest(name, result=result, code=code):
                        self.assertFalse(self.is_green(code, **{name: result}))

    def test_a_job_that_was_skipped(self):
        for name, lines in self.jobs.items():
            with self.subTest(name):
                self.assertFalse(self.is_green("", **{name: "skipped"}))
                self.assertFalse(self.is_green("true", **{name: "skipped"}))
                self.assertEqual(self.is_green("false", **{name: "skipped"}), needs_of(lines) == ["changes"])

    def test_documents_alone(self):
        waiting = {name: "skipped" for name, lines in self.jobs.items() if needs_of(lines) == ["changes"]}
        self.assertEqual(self.jobs.keys() - waiting, {"changes", "deny"})
        self.assertTrue(self.is_green("false", **waiting))
        for changes in ["failure", "cancelled", "skipped"]:
            self.assertFalse(self.is_green("false", **waiting | {"changes": changes}), changes)


if __name__ == "__main__":
    unittest.main()
