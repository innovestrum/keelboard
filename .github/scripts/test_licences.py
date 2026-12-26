import tempfile
import unittest
from pathlib import Path

import licences

MIT = f"Copyright (c) Somebody\n{licences.MARKS['MIT']}\n"
APACHE = "Apache License\n   Version 2.0, January 2004\n"


class Licences(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def package(self, name, licence, repository=None, license_file=None, **files):
        folder = self.root / name
        folder.mkdir()
        for file, text in files.items():
            (folder / file).write_text(text)
        return {"name": name, "version": "1.0.0", "license": licence, "repository": repository, "license_file": license_file,
                "manifest_path": str(folder / "Cargo.toml")}

    def crate(self, name, more="", dependencies=()):
        folder = self.root / name
        (folder / "src").mkdir(parents=True)
        (folder / "src/lib.rs").touch()
        lines = "".join(f'[{table}]\n{other} = {{ path = "../{other}"{extra} }}\n' for table, other, extra in dependencies)
        (folder / "Cargo.toml").write_text(f'[package]\nname = "{name}"\nversion = "1.0.0"\nedition = "2021"\n{more}\n{lines}')
        return folder

    def test_counts_only_what_is_in_a_program(self):
        for name in ("deep", "macro-tool", "only-dev", "only-build", "only-windows", "only-linux", "optional"):
            self.crate(name)
        self.crate("normal", dependencies=[("dependencies", "deep", "")])
        self.crate("macros", "[lib]\nproc-macro = true", [("dependencies", "macro-tool", "")])
        folder = self.crate("root", dependencies=[
            ("dependencies", "normal", ""), ("target.'cfg(unix)'.dependencies", "macros", ""),
            ("target.'cfg(windows)'.dependencies", "only-windows", ""),
            ("target.'cfg(target_os = \"linux\")'.dependencies", "only-linux", ""),
            ("target.'cfg(all())'.dependencies", "optional", ", optional = true"),
            ("dev-dependencies", "only-dev", ""), ("build-dependencies", "only-build", "")])
        (folder / "build.rs").write_text("fn main() {}")
        licences.cargo(folder, "generate-lockfile", "--offline")

        def names(*options):
            return [package["name"] for package in licences.crates(folder, *options)]

        self.assertEqual(names(), ["deep", "macros", "normal", "only-linux", "root"])
        self.assertIn("optional", names("--features", "optional"))

    def test_names_every_crate_without_a_text_that_fits(self):
        packages = [self.package("good", "MIT", LICENSE=MIT),
                    self.package("bare", "MIT", "https://example.org/some/repo.git", README="MIT"),
                    self.package("half", "MIT AND BSD-3-Clause", LICENSE=MIT),
                    self.package("another", "Apache-2.0", LICENSE=MIT),
                    self.package("unknown", "Made-Up-1.0", LICENSE=MIT),
                    self.package("silent", None, NOTICE="x"),
                    self.package("part", "MIT")]
        (self.root / "part/copied").mkdir()
        (self.root / "part/copied/LICENSE").write_text(MIT)
        with self.assertRaises(SystemExit) as stopped:
            licences.of_crates(packages, self.root)
        said = str(stopped.exception)
        for name in ("bare", "half", "another", "unknown", "silent", "part"):
            self.assertIn(f"\n  {name} 1.0.0, ", said)
        self.assertIn("https://example.org/some/repo.git: some-repo.txt", said)
        self.assertNotIn("good", said)

    def test_takes_the_stored_text_only_if_it_fits(self):
        (self.root / "some-repo.txt").write_text(MIT)
        url = "https://example.org/some/repo"
        self.assertEqual(licences.of_crates([self.package("bare", "MIT", url)], self.root), [("bare 1.0.0", "MIT", [MIT])])
        with self.assertRaises(SystemExit):
            licences.of_crates([self.package("changed", "Apache-2.0", url)], self.root)

    def test_reads_a_choice(self):
        for licence, texts, fits in [
            ("MIT OR Apache-2.0", [MIT], True), ("MIT/Apache-2.0", [APACHE], True), ("MIT OR Apache-2.0", [], False),
            ("MIT AND Apache-2.0", [MIT], False), ("MIT AND Apache-2.0", [MIT, APACHE], True),
            ("(MIT OR Apache-2.0) AND Zlib", [MIT], False), ("Made-Up-1.0 OR MIT", [MIT], True),
            ("Apache-2.0 WITH LLVM-exception", [APACHE], False), (None, [MIT], False),
        ]:
            with self.subTest(licence=licence, texts=len(texts)):
                self.assertIs(licences.fits(licence, texts), fits)

    def test_finds_the_texts_wherever_a_crate_has_them(self):
        for file in ("LICENSE.httprouter", "src/tables/LICENSE-UNICODE", "LICENSES/MIT.txt", "NOTICE", "copying.md",
                     ".github/LICENSE", "src/license.rs", "src/lib.rs", "vendor/LICENSE"):
            (self.root / file).parent.mkdir(parents=True, exist_ok=True)
            (self.root / file).write_text(file)
        own, deeper = licences.texts(self.root, leave_out="vendor")
        self.assertCountEqual(own, ["LICENSE.httprouter", "LICENSES/MIT.txt", "NOTICE", "copying.md"])
        self.assertEqual(deeper, ["src/tables/LICENSE-UNICODE"])

    def test_takes_a_file_that_the_crate_names_and_an_old_encoding(self):
        package = self.package("named", None, license_file="terms.txt")
        (self.root / "named/terms.txt").write_bytes("© Zoë".encode("latin-1"))
        self.assertEqual(licences.of_crates([package], self.root), [("named 1.0.0", "in its text", ["© Zoë"])])

    def test_stops_at_a_file_that_is_no_text(self):
        (self.root / "NOTICE").write_text("© Zoë", encoding="utf-16")
        with self.assertRaisesRegex(SystemExit, "NOTICE isn't plain text"):
            licences.texts(self.root)

    def test_writes_each_text_once(self):
        text = licences.write("1.0", [("Crates", [("a 1", "MIT", [MIT]), ("b 2", "MIT", [APACHE, MIT.replace("\n", "  \n")])])])
        self.assertEqual(text.count("Copyright (c) Somebody"), 1)
        self.assertRegex(text, r"a 1 +MIT +1\n +b 2 +MIT +1, 2\n")


if __name__ == "__main__":
    unittest.main()
