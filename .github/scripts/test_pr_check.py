import unittest

import pr_check as c


class Subjects(unittest.TestCase):
    def test_accepts(self):
        for s in ["feat(store): add drop", "fix: keep order", "chore(harness)!: rename skills", "ci(ci): pin actions"]:
            self.assertEqual(c.subject_errors("title", s), [], s)

    def test_rejects(self):
        for s in ["Add drop", "feat(store): Add drop", "feat(ui): add page", "feat(store):add", "feat: ADR-0002 lands", "feat: x "]:
            self.assertTrue(c.subject_errors("title", s), s)


class Links(unittest.TestCase):
    def test_body_link(self):
        self.assertEqual(c.link_errors("Closes #2"), [])
        self.assertEqual(c.link_errors("refs #12 and more"), [])
        self.assertTrue(c.link_errors("see issue 2"))
        self.assertTrue(c.link_errors(None))
        self.assertTrue(c.link_errors("Closes #2a"))


class Size(unittest.TestCase):
    NUMSTAT = "500\t0\tsrc/a.rs\n200\t3\tCargo.lock\n90\t0\tdocs/roadmap.md\n-\t-\tlogo.png\n120\t0\tLICENSE-MIT\n"

    def test_counts_only_hand_written(self):
        self.assertEqual(c.counted_additions(self.NUMSTAT), 500)

    def test_cap_and_label(self):
        self.assertEqual(c.size_errors(600, set()), [])
        self.assertTrue(c.size_errors(601, set()))
        self.assertEqual(c.size_errors(601, {"large-change"}), [])

    def test_large_files(self):
        self.assertEqual(c.large_file_errors({"a": 512 * 1024}), [])
        self.assertTrue(c.large_file_errors({"a": 512 * 1024 + 1}))


class Tree(unittest.TestCase):
    def test_sizes_skip_gitlinks_and_keep_odd_names(self):
        out = "100644 blob aa    12\tsrc/é.rs\0" "160000 commit bb       -\tvendor/sub\0" "100644 blob cc 999\ta b.bin\0"
        self.assertEqual(c.parse_ls_tree(out), {"src/é.rs": 12, "a b.bin": 999})


if __name__ == "__main__":
    unittest.main()
