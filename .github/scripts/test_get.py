"""plugin/get.sh (ADR-0023) and install.sh (ADR-0033) against a download place of its own: HTTPS on 127.0.0.1, with a certificate that
only curl in this test trusts, with checksums of its own beside the script. PROGRAM names a built program to serve in
place of the small stand-in.
"""

import hashlib
import http.server
import os
import platform
import shutil
import signal
import ssl
import subprocess
import tempfile
import threading
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).parents[2]
FILE = f"keelboard-{platform.system()}-{platform.machine()}"
STAND_IN = b"#!/bin/sh\necho keelboard 9.9.9\n"
TEXTS = "LICENSES.txt"
REPOSITORY = "https://github.com/innovestrum/keelboard/raw/main"
OLD = b"#!/bin/sh\necho an older one\n"
OLD_TEXTS = b"older licences"
# Without the folder of a keelboard that this computer may have.
PATH = "/usr/bin:/bin:/usr/sbin:/sbin"


class Place(http.server.BaseHTTPRequestHandler):
    files = {}
    asked = []
    redirect = None

    def do_GET(self):
        self.asked.append(self.path)
        body = self.files.get(self.path.strip("/"))
        if self.redirect:
            self.send_response(302)
            self.send_header("Location", self.redirect + self.path)
            body = b""
        else:
            self.send_response(404 if body is None else 200)
        # Without a length, curl with OpenSSL 3 takes the end of the connection for a cut-off file.
        self.send_header("Content-Length", str(len(body or b"")))
        self.end_headers()
        self.wfile.write(body or b"")

    def log_message(self, *_):
        pass


def serve(test, certificate=None):
    """A place of its own on a free port: `(its address, its class)`."""
    place = type("P", (Place,), {"files": {}, "asked": []})
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), place)
    if certificate:
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(certificate)
        server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    test.addCleanup(server.server_close)
    test.addCleanup(server.shutdown)
    return f"{'https' if certificate else 'http'}://127.0.0.1:{server.server_port}", place


def sums(files):
    return "".join(f"{hashlib.sha256(body).hexdigest()}  {name}\n" for name, body in files.items())


class Computer(unittest.TestCase):
    """One with the place's files and none of keelboard's."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.trusted = self.certificate("ours")
        self.url, self.place = serve(self, self.trusted)
        self.plugin()
        self.new, self.version = STAND_IN, "9.9.9"
        if program := os.environ.get("PROGRAM"):
            self.new = Path(program).read_bytes()
            said = subprocess.run([program, "--version"], capture_output=True, text=True, check=True).stdout
            self.version = said.split()[1]
        self.offer(self.new)
        self.program = self.root / ".local/bin/keelboard"
        self.texts = self.root / ".local/bin/keelboard-LICENSES.txt"

    def certificate(self, name):
        """A new key and its certificate, in one file."""
        key, both = self.root / f"{name}.key", self.root / f"{name}.pem"
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=127.0.0.1",
                        "-addext", "subjectAltName=IP:127.0.0.1", "-keyout", key, "-out", both],
                       check=True, capture_output=True)
        both.write_bytes(both.read_bytes() + key.read_bytes())
        return both

    def plugin(self):
        """A copy of the script, since the checksums lie beside it."""
        self.script = self.root / "plugin/get.sh"
        self.script.parent.mkdir()
        shutil.copy(ROOT / "plugin/get.sh", self.script)

    def names(self, files, version=None):
        """What the plugin takes for the right ones."""
        text = f"# version\n{version or self.version}  version\n" + sums(files)
        (self.script.parent / "program.txt").write_text(text)

    def offer(self, body):
        self.place.files = {TEXTS: b"licences", FILE: body, "keelboard-Plan9-mips": b"another one"}
        self.names(self.place.files)

    def older(self):
        self.program.parent.mkdir(parents=True)
        self.program.write_bytes(OLD)
        self.program.chmod(0o755)
        self.texts.write_bytes(OLD_TEXTS)

    def get(self, *args, url=None, path="", rest=PATH, **more):
        env = {"HOME": str(self.root), "PATH": path + rest, "KEELBOARD_DOWNLOAD_URL": url or self.url,
               "CURL_CA_BUNDLE": str(self.trusted), "no_proxy": "*", **more}
        return subprocess.run(["/bin/sh", self.script, *args], env=env, capture_output=True, text=True, timeout=60)

    def pretend(self, **commands):
        """A folder for the front of the PATH, with commands that print these texts."""
        folder = self.root / "pretend"
        folder.mkdir()
        for name, line in commands.items():
            (folder / name).write_text(f"#!/bin/sh\n{line}\n")
            (folder / name).chmod(0o755)
        return f"{folder}:"

    def assert_refused(self, done, *words, texts=OLD_TEXTS):
        self.assertNotEqual(done.returncode, 0, done.stdout)
        for word in words:
            self.assertIn(word, done.stderr)
        self.assertEqual(self.program.read_bytes(), OLD)
        self.assertEqual(self.texts.read_bytes(), texts)
        self.assert_nothing_else()

    def assert_nothing_else(self):
        self.assertEqual({p.name for p in self.program.parent.iterdir()}, {self.program.name, self.texts.name})


class Get(Computer):
    def test_puts_the_program_in_place(self):
        done = self.get()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.program.read_bytes(), self.new)
        said = subprocess.run([self.program, "--version"], capture_output=True, text=True, check=True).stdout.strip()
        self.assertIn(f"{said} is in {self.program}", done.stdout)
        self.assertIn(f'export PATH="{self.program.parent}:$PATH"', done.stdout)
        self.assertEqual(self.texts.read_bytes(), b"licences")
        self.assertIn(f"are in {self.texts}\n", done.stdout)
        self.assertEqual(self.texts.stat().st_mode & 0o777, 0o644)
        self.assert_nothing_else()

    def test_leaves_one_that_came_meanwhile_if_told_so(self):
        """Somebody builds the program while this one is on its way."""
        path = self.pretend(chmod='printf built >"$HOME/.local/bin/keelboard"; exec /bin/chmod "$@"')
        done = self.get("--if-none", path=path)
        self.assertIn("is there by now", done.stderr)
        self.assertEqual(done.returncode, 1)
        self.assertEqual([p.name for p in self.program.parent.iterdir()], ["keelboard"])
        self.assertEqual(self.program.read_bytes(), b"built")
        self.program.unlink()
        self.assertEqual(self.get("--if-none").returncode, 0)

    def test_takes_another_folder(self):
        folder = self.root / "with a space"
        self.assertEqual(self.get(folder).returncode, 0)
        self.assertEqual((folder / "keelboard").read_bytes(), self.new)
        self.assertEqual((folder / self.texts.name).read_bytes(), b"licences")
        self.assertFalse(self.program.parent.exists())

    def test_replaces_an_older_one_that_is_in_use(self):
        self.older()
        with self.program.open("rb") as in_use:
            done = self.get(path=f"{self.program.parent}:")
            self.assertEqual(in_use.read(), OLD)
        self.assertEqual(self.program.read_bytes(), self.new)
        self.assertEqual(self.texts.read_bytes(), b"licences")
        self.assertIn("keeps the old one", done.stdout)
        self.assertNotIn("export PATH", done.stdout)

    def test_names_another_one_that_the_terminal_starts_first(self):
        path = self.pretend(keelboard="exit 0")
        self.assertIn(f"starts another one first: {path[:-1]}/keelboard", self.get(path=path).stdout)

    def test_refuses_a_changed_file_also_if_the_checksums_beside_it_were_changed_too(self):
        self.older()
        for name in (FILE, TEXTS):
            with self.subTest(name):
                self.offer(self.new)
                self.place.files[name] += b"\n"
                self.place.files["SHA256SUMS"] = sums(self.place.files).encode()
                self.assert_refused(self.get(), f"{name} from {self.url} is not the one of keelboard {self.version}")
        self.assertNotIn("/SHA256SUMS", self.place.asked)

    def test_refuses_a_file_without_a_checksum(self):
        self.older()
        for name in (FILE, TEXTS):
            with self.subTest(name):
                named = {n: body for n, body in self.place.files.items() if n != name}
                self.names({**named, f"{name}.old": self.place.files[name]})
                self.assert_refused(self.get(), f"has no checksum for {name}")
                self.assertNotIn(f"/{name}", self.place.asked)
                self.offer(self.new)

    def test_refuses_to_guess_which_version_is_meant(self):
        self.older()
        named = self.script.parent / "program.txt"
        named.write_text(sums(self.place.files))
        self.assert_refused(self.get(), f"{named} is missing or names no version")
        named.unlink()
        self.assert_refused(self.get(), f"{named} is missing or names no version")
        self.assertEqual(self.place.asked, [])

    def test_refuses_a_program_of_another_version(self):
        """The checksums of one release under the number of another."""
        self.older()
        self.names(self.place.files, version="9.9.10")
        self.assert_refused(self.get(), f"says that it is keelboard {self.version}, and not keelboard 9.9.10")

    def test_goes_to_the_release_that_it_names_and_never_to_the_newest(self):
        path = self.pretend(curl='for last; do :; done; echo "$last" >>"$HOME/asked"; exit 6')
        self.assertEqual(self.get(path=path, KEELBOARD_DOWNLOAD_URL="").returncode, 1)
        release = f"https://github.com/innovestrum/keelboard/releases/download/v{self.version}"
        self.assertEqual((self.root / "asked").read_text(), f"{release}/{FILE}\n")

    def test_refuses_http_even_after_a_redirect(self):
        self.older()
        plain, place = serve(self)
        place.files = self.place.files
        self.assert_refused(self.get(url=plain), f"{plain}/{FILE} did not download")
        self.place.redirect = plain
        self.assert_refused(self.get(), "did not download")
        self.assertEqual((self.place.asked, place.asked), ([f"/{FILE}"], []))

    def test_refuses_a_certificate_nobody_vouches_for(self):
        self.older()
        self.trusted = self.certificate("another")
        self.assert_refused(self.get(), "did not download")
        self.assertEqual(self.place.asked, [])

    def test_keeps_the_old_one_if_the_download_fails(self):
        self.older()
        for name in (FILE, TEXTS):
            with self.subTest(name):
                self.offer(self.new)
                del self.place.files[name]
                self.assert_refused(self.get(), f"there is no {name} at {self.url}")

    def test_does_not_believe_curl_that_all_went_well(self):
        """curl 8.14.1 with --retry ends with 0 after a 404."""
        self.older()
        path = self.pretend(curl='/usr/bin/curl "$@" || exit 0')
        for name in (FILE, TEXTS):
            with self.subTest(name):
                self.offer(self.new)
                del self.place.files[name]
                self.assert_refused(self.get(path=path), f"there is no {name} at {self.url}")

    def test_a_rename_that_fails(self):
        """The texts go first: at worst the old program has new texts, never the other way round."""
        self.older()
        path = self.pretend(mv='case "$*" in *"$FAILS") exit 1 ;; esac\nexec /bin/mv "$@"')
        for failing, texts in ((self.texts, OLD_TEXTS), (self.program, b"licences")):
            with self.subTest(failing.name):
                self.assert_refused(self.get(path=path, FAILS=str(failing)), f"{failing} could not be replaced", texts=texts)

    def test_several_at_once(self):
        with ThreadPoolExecutor(4) as pool:
            for done in pool.map(lambda _: self.get(), range(4)):
                self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.program.read_bytes(), self.texts.read_bytes()), (self.new, b"licences"))
        self.assert_nothing_else()

    def test_leaves_a_folder_of_that_name_alone(self):
        for folder in (self.program, self.texts):
            with self.subTest(folder.name):
                folder.mkdir(parents=True)
                done = self.get()
                self.assertIn(f"{folder} is a folder", done.stderr)
                self.assertNotEqual(done.returncode, 0)
                self.assertEqual(list(folder.iterdir()), [])
                self.assertEqual(list(folder.parent.iterdir()), [folder])
                folder.rmdir()

    @unittest.skipIf(os.geteuid() == 0, "root can write anywhere")
    def test_names_the_folder_it_cannot_write_into(self):
        """Not every mkdir and mktemp does."""
        folder = self.root / "shut"
        folder.mkdir(mode=0o555)
        self.assertIn(f"nothing can be written into {folder}", self.get(folder).stderr)
        self.assertIn(f"the folder {folder}/deeper could not be made", self.get(folder / "deeper").stderr)

    def test_says_that_it_needs_curl(self):
        self.older()
        path = self.pretend(uname='[ "$1" = -s ] && echo Linux || echo x86_64')
        self.assert_refused(self.get(path=path[:-1], rest=""), "needs curl")

    def test_keeps_the_old_one_if_the_new_one_does_not_start(self):
        self.older()
        self.offer(b"#!/bin/sh\nexit 1\n")
        self.assert_refused(self.get(), "does not start here")

    def test_says_how_to_build_where_there_is_no_ready_one(self):
        self.older()
        path = self.pretend(uname='[ "$1" = -s ] && echo FreeBSD || echo riscv64')
        for done, words in ((self.get(path=path), "FreeBSD on riscv64"),
                            (self.get(url=self.url + "/no-release"), f"there is no {FILE} at {self.url}/no-release")):
            self.assert_refused(done, words, "cargo install --git", f" --tag v{self.version} ")
            self.assertEqual(done.returncode, 3)

    def test_a_network_that_is_down_is_no_reason_to_build(self):
        self.older()
        done = self.get(url="https://127.0.0.1:1")
        self.assert_refused(done, "did not download")
        self.assertNotIn("cargo", done.stderr)
        self.assertEqual(done.returncode, 1)

    def test_takes_the_program_for_the_chip_under_rosetta(self):
        self.place.files = {"keelboard-Darwin-arm64": STAND_IN, TEXTS: b"licences"}
        self.names(self.place.files, version="9.9.9")
        path = self.pretend(uname='[ "$1" = -s ] && echo Darwin || echo x86_64', sysctl="echo 1")
        self.assertEqual(self.get(path=path).returncode, 0)


class Install(Computer):
    """install.sh, and the line of the directory plugin that runs it (ADR-0033): the files of this commit from the test's own
    place, so nothing here says that GitHub hands them out under that address."""

    def setUp(self):
        super().setUp()
        self.older()
        (self.root / "tmp").mkdir()
        # A Mac's own doesn't go by TMPDIR.
        self.path = self.pretend(mktemp='[ $# != 1 ] || set -- -d "$HOME/tmp/keelboard.XXXXXX"\nexec /usr/bin/mktemp "$@"')
        self.script_text = self.at_ours((ROOT / "install.sh").read_text(), self.url)
        self.line = self.at_ours((ROOT / "directory-plugin/install.txt").read_text().strip(), self.url)
        self.serve()

    def at_ours(self, text, url):
        found = [line for line in text.splitlines() if REPOSITORY in line and not line.startswith("#")]
        self.assertEqual(len(found), 1, text)
        return text.replace(REPOSITORY, f"{url}/raw")

    def serve(self):
        self.place.files |= {"raw/install.sh": self.script_text.encode(),
                             "raw/plugin/get.sh": (ROOT / "plugin/get.sh").read_bytes(),
                             "raw/plugin/program.txt": (self.script.parent / "program.txt").read_bytes()}

    def env(self, path=None, **more):
        return {"HOME": str(self.root), "PATH": self.path + PATH if path is None else path, "KEELBOARD_DOWNLOAD_URL": self.url,
                "CURL_CA_BUNDLE": str(self.trusted), "no_proxy": "*", **more}

    def sh(self, *args, **more):
        text = more.pop("text", self.script_text)
        return subprocess.run(["/bin/sh", *args], input=text, env=self.env(**more), capture_output=True, text=True, timeout=60)

    def assert_clean(self):
        self.assertEqual(list((self.root / "tmp").iterdir()), [])

    def assert_nothing_done(self, done, *words):
        self.assert_refused(done, *words)
        self.assert_clean()

    def test_the_line_puts_the_program_in_place(self):
        done = self.sh("-c", self.line, text="")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.program.read_bytes(), self.texts.read_bytes()), (self.new, b"licences"))
        self.assert_nothing_else()
        self.assert_clean()

    def test_the_line_with_a_folder_leaves_the_program_in_use_alone(self):
        folder = self.root / "with a space"
        done = self.sh("-c", f"{self.line} -s -- '{folder}'", text="")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((folder / "keelboard").read_bytes(), self.new)
        self.assertEqual(self.program.read_bytes(), OLD)
        self.assert_clean()

    def test_no_network(self):
        gone = "https://127.0.0.1:1"
        done = self.sh("-c", self.line.replace(self.url, gone), text="")
        self.assertIn("curl: (7)", done.stderr)
        # `sh` had nothing to do. ADR-0033 says so.
        self.assertEqual(done.returncode, 0)
        self.assertEqual(self.program.read_bytes(), OLD)
        # It goes away after the script itself has come.
        self.assert_nothing_done(self.sh(text=self.script_text.replace(self.url, gone)), "get.sh did not download")

    def test_one_of_the_two_files_is_missing_or_empty(self):
        for name in ("get.sh", "program.txt"):
            for body in (None, b""):
                with self.subTest(name, body=body):
                    self.serve()
                    self.place.asked.clear()
                    self.place.files[f"raw/plugin/{name}"] = body
                    self.assert_nothing_done(self.sh(), f"{name} did not download")
                    self.assertNotIn(f"/{FILE}", self.place.asked)

    def test_a_file_with_another_checksum(self):
        for name in (FILE, TEXTS):
            with self.subTest(name):
                self.offer(self.new)
                self.serve()
                self.place.files[name] += b"\n"
                self.assert_nothing_done(self.sh(), f"{name} from {self.url} is not the one of keelboard {self.version}")

    def test_no_curl_for_the_second_step(self):
        """The script itself came with something else."""
        self.assert_nothing_done(self.sh(path=self.path[:-1]), "needs curl")

    def test_http_and_a_redirect_to_it(self):
        plain, place = serve(self)
        place.files = self.place.files
        self.assert_nothing_done(self.sh(text=self.script_text.replace(self.url, plain)), "get.sh did not download")
        self.place.redirect = plain
        self.assert_nothing_done(self.sh(), "get.sh did not download")
        self.assertEqual(place.asked, [])

    def test_the_exit_code_is_the_one_of_get_sh(self):
        del self.place.files[FILE]
        done = self.sh()
        self.assert_nothing_done(done, "cargo install --git")
        self.assertEqual(done.returncode, 3)

    def test_half_of_it_does_nothing(self):
        """Not even without its folder: that would put the program in the place of the one in use."""
        text = self.script_text.rstrip()
        self.assertTrue(text.endswith('{ main "$@"; }'))
        ends = {i for i, sign in enumerate(text) if sign == "\n"} | set(range(len(text) - 20, len(text)))
        for end in ends:
            self.sh("-s", "--", str(self.root / "new"), text=text[:end])
            self.assertEqual(self.place.asked, [], text[:end][-60:])
        self.assert_clean()
        self.assertEqual(self.sh("-s", "--", str(self.root / "new"), text=text).returncode, 0)

    def test_killed_halfway(self):
        """While it gets get.sh, and while that gets the program."""
        held = self.root / "held"
        curl = self.root / "pretend/curl"
        for name in ("get.sh", FILE):
            curl.write_text(f'#!/bin/sh\ncase "$*" in */{name}) : >"$HOME/held"; exec sleep 60 ;; esac\nexec /usr/bin/curl "$@"\n')
            curl.chmod(0o755)
            for sign in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
                with self.subTest(name, sign=sign):
                    run = subprocess.Popen(["/bin/sh"], env=self.env(), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                           stderr=subprocess.PIPE, text=True, start_new_session=True)
                    run.stdin.write(self.script_text)
                    run.stdin.close()
                    end = time.monotonic() + 20
                    while not held.exists() and time.monotonic() < end:
                        time.sleep(0.02)
                    self.assertTrue(held.exists())
                    # All of it, as Ctrl-C and a closed window do.
                    os.killpg(run.pid, sign)
                    self.assertNotEqual(run.wait(20), 0)
                    run.stdout.close()
                    run.stderr.close()
                    held.unlink()
                    self.assertEqual((self.program.read_bytes(), self.texts.read_bytes()), (OLD, OLD_TEXTS))
                    self.assert_nothing_else()
                    self.assert_clean()

    def test_neither_script_reads_what_comes_after_it(self):
        """In a pipe that is the rest of the script. For install.sh also if curl or get.sh came to read it."""
        (self.root / "install.sh").write_text(self.script_text)
        curl = self.root / "pretend/curl"
        curl.write_text('#!/bin/sh\ncase "$*" in */get.sh | */program.txt) cat >/dev/null ;; esac\nexec /usr/bin/curl "$@"\n')
        curl.chmod(0o755)
        self.place.files["raw/plugin/get.sh"] = b"cat >/dev/null\n" + self.place.files["raw/plugin/get.sh"]
        for script in (self.root / "install.sh", self.script):
            with self.subTest(script.name):
                read, write = os.pipe()
                os.write(write, b"the rest\n")
                os.close(write)
                with open(read, "rb") as rest:
                    done = subprocess.run(["/bin/sh", script], stdin=rest, env=self.env(), capture_output=True, text=True, timeout=60)
                    self.assertEqual(done.returncode, 0, done.stderr)
                    self.assertEqual(rest.read(), b"the rest\n")


if __name__ == "__main__":
    unittest.main()
